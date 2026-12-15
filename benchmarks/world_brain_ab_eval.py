#!/usr/bin/env python3
"""Closed-book A/B benchmark for the creative 'How the World Works' sub-brain.

Evaluates 10 cross-disciplinary first-principles questions (`W1`–`W10`) using
the frozen local model (`Qwen4-35B-A3B-Unbound` at `http://127.0.0.1:8000/v1`,
temp=0.1, max_tokens=4096, zero web search).

Modes:
  --baseline-only   Evaluate only `control` (base model with no memory) and
                    save `benchmarks/world_brain_baseline.json`.
  (default)         Run full A/B: `control`, `main_brain` (`~/.locira`), and
                    `direct_world` (`--project <subbrain>`), plus read-only SQLite
                    coverage audit, saving `benchmarks/world_brain_ab_scorecard.json`.
"""

from __future__ import annotations

import argparse
import json
import os
import sqlite3
import statistics
import subprocess
import time
import urllib.request
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parent.parent
LOCIRA_BIN = os.environ.get("LOCIRA_BIN", "/home/ai/.local/bin/locira")
MAIN_HOME = os.environ.get("LOCIRA_HOME", "/home/ai/.locira")
DEFAULT_WORLD_SUBBRAIN = os.environ.get("WORLD_SUBBRAIN", "/home/ai/.locira/sub-brains/world")
LLM_URL = os.environ.get("LLM_URL", "http://127.0.0.1:8000/v1/chat/completions")
MODEL_ID = os.environ.get("LLM_MODEL", "Qwen4-35B-A3B-Unbound")
TEMPERATURE = 0.1
MAX_TOKENS = 4096
RECALL_BUDGET = 1500
MAX_PLAYBOOK_CHARS = 900
MAX_ITEM_CHARS = 600
BASELINE_PATH = REPO_ROOT / "benchmarks" / "world_brain_baseline.json"
SCORECARD_PATH = REPO_ROOT / "benchmarks" / "world_brain_ab_scorecard.json"


@dataclass(frozen=True)
class WorldQuestion:
    qid: str
    domain: str
    question: str
    ground_truth: str
    coverage_terms: tuple[str, ...]


QUESTIONS: list[WorldQuestion] = [
    WorldQuestion(
        qid="W1_braess_spring_paradox",
        domain="Networks & Mechanical Analogies",
        question=(
            "In the classic 4,000-driver Braess's Paradox diamond road network (Start->A: T/100, "
            "Start->B: 45 min, A->End: 45 min, B->End: T/100), what is the exact equilibrium travel "
            "time per driver before and after adding a 0-minute A->B bridge? Also, what happens in "
            "the Cohen & Horowitz (1991) mechanical spring-and-string analog when the taut central "
            "support string is cut, and why?"
        ),
        ground_truth=(
            "Before bridge: 2,000 take Start->A->End and 2,000 take Start->B->End, each taking "
            "20 + 45 = 65 minutes. Adding the 0-minute A->B bridge creates a dominant strategy "
            "Start->A->B->End for all 4,000 drivers, raising equilibrium travel time to 40 + 40 = 80 minutes "
            "(+15 min slower). In Cohen & Horowitz (1991), cutting the taut central coupling string "
            "causes the hanging weight to RISE upward, because the network shifts from series to "
            "parallel load-sharing across the two elastic springs (stiffness doubles / shorter extension)."
        ),
        coverage_terms=("braess", "cohen", "horowitz", "80 min", "65 min", "spring"),
    ),
    WorldQuestion(
        qid="W2_urban_kleiber_scaling",
        domain="Scaling Laws (Cities vs. Biology)",
        question=(
            "In Geoffrey West and Luis Bettencourt's urban scaling framework vs. Kleiber's biological "
            "metabolic scaling law, what are the three approximate scaling exponent regimes (beta) for "
            "(1) urban material infrastructure, (2) household/individual needs, and (3) socioeconomic "
            "output like patents/GDP/crime—and why does superlinear scaling produce finite-time "
            "singularities unless innovation resets occur, whereas Kleiber's 3/4 sublinear scaling "
            "caps organism growth?"
        ),
        ground_truth=(
            "Urban infrastructure (roads, cables, pipes) scales sublinearly at beta ≈ 0.85 (~15% economies "
            "of scale per doubling); household needs (housing, water, jobs) scale linearly at beta ≈ 1.0; "
            "socioeconomic outputs (patents, wages, GDP, crime, disease) scale superlinearly at beta ≈ 1.15. "
            "Kleiber's metabolic scaling has beta = 3/4 (0.75 < 1), meaning supply grows slower than mass (~M^1), "
            "forcing biological growth to plateau/stop at asymptotic adult size. Superlinear wealth/resource "
            "scaling (beta > 1) grows faster than population/maintenance, driving accelerating pace of life and "
            "a theoretical finite-time singularity (boom-to-collapse) unless discrete paradigm-shifting "
            "innovation cycles reset the carrying-capacity curve before the singularity hits."
        ),
        coverage_terms=("bettencourt", "0.85", "1.15", "kleiber", "singularity", "superlinear"),
    ),
    WorldQuestion(
        qid="W3_euv_lithography_physics",
        domain="Industrial Physics & Semiconductors",
        question=(
            "Why do modern ASML EUV lithography machines use 13.5 nm light generated by firing a "
            "dual-pulse CO2 laser at ~50,000 falling molten tin droplets per second inside a vacuum, "
            "why are refractive glass lenses completely unusable, how do the mirrors reflect 13.5 nm "
            "radiation (exact material pair and approximate bilayer count), and roughly what fraction "
            "of source EUV light reaches the silicon wafer?"
        ),
        ground_truth=(
            "At 13.5 nm wavelength, virtually all solid materials and gases strongly absorb EUV photons "
            "(requiring near-vacuum and making refractive glass/quartz lenses opaque). Instead, ASML uses "
            "reflective Bragg multilayer mirrors (~40–50 alternating bilayers of molybdenum and silicon, Mo/Si, "
            "with ~6.9 nm period), each achieving only ~70% peak reflectivity (absorbing ~30%). Across ~10–11 "
            "mirror reflections from collector to wafer (plus pellicle/reticle losses), net optical transmission "
            "is only ~1% to <2%, which is why a high-power dual-pulse CO2 laser hits ~50,000 tin droplets/sec "
            "(pre-pulse pancakes each droplet, main pulse vaporizes it into EUV-emitting Sn plasma)."
        ),
        coverage_terms=("13.5 nm", "asml", "tin", "molybdenum", "bragg", "50,000"),
    ),
    WorldQuestion(
        qid="W4_landauer_reversible_limit",
        domain="Physics of Information & Computing",
        question=(
            "According to Landauer's principle, what exact fundamental physical formula sets the "
            "minimum heat dissipated per computational operation (and its approximate value in joules "
            "at 300 K), which exact logical operation incurs that cost (versus reading, copying, or "
            "Toffoli/Fredkin gates), and roughly how many orders of magnitude above this limit do "
            "modern CMOS transistors still dissipate per bit operation?"
        ),
        ground_truth=(
            "Minimum heat dissipated is k_B * T * ln(2) (≈ 2.87e-21 J, or ~2.9 zJ / 18 meV at T = 300 K). "
            "It is specifically incurred by logically IRREVERSIBLE operations that compress phase space "
            "(such as resetting/erasing 1 bit, where 2 logical states map to 1), NOT by reading, reversible "
            "copying, or logically reversible gates like Toffoli/Fredkin/CNOT. Modern CMOS switching dissipates "
            "roughly ~1e-17 to 1e-15 J per bit op—still ~10^4 to 10^6 (4 to 6 orders of magnitude) above "
            "the Landauer limit."
        ),
        coverage_terms=("landauer", "ln 2", "2.87", "erasure", "toffoli", "cmos"),
    ),
    WorldQuestion(
        qid="W5_dark_oxygen_2024",
        domain="Earth Systems & 2024 Deep-Sea Discovery",
        question=(
            "In Andrew Sweetman et al.'s July 2024 Nature Geoscience study reporting 'dark oxygen' "
            "production at ~4,000 m depth in the Pacific Clarion-Clipperton Zone, what mechanism did "
            "the authors propose generates O2 without sunlight, what approximate maximum voltage "
            "potentials did they measure across individual polymetallic nodule surfaces (compared to "
            "seawater electrolysis), and what major methodological critiques were subsequently raised?"
        ),
        ground_truth=(
            "Sweetman et al. (July 2024) proposed that polymetallic (manganese) nodules act as natural "
            "'geobatteries' splitting seawater electrochemically without photosynthesis. They measured "
            "surface electrical potentials up to ~0.95 V on individual nodules—below the ~1.23 V (practically "
            "~1.5+ V with overpotential) needed for seawater electrolysis, hypothesizing stacked nodules "
            "could sum voltages in series. Major subsequent critiques (including deep-sea researchers and "
            "metals-exploration groups) noted: no H2 evolution stoichiometry was measured, battery charge/energy "
            "would deplete quickly rather than sustain ongoing O2, trapped surface air bubbles / micro-leakage "
            "in benthic lander incubation chambers during deployment could explain the O2 rises, and pressure "
            "changes on recovery affect readings."
        ),
        coverage_terms=("sweetman", "dark oxygen", "clarion-clipperton", "0.95", "geobattery", "nodules"),
    ),
    WorldQuestion(
        qid="W6_iberian_blackout_2025_inertia",
        domain="Grid Physics & Apr 2025 Blackout",
        question=(
            "What happened in the April 28, 2025 Iberian Peninsula blackout (Spain & Portugal) in "
            "terms of synchronous grid physics: what is the European Continental nominal frequency and "
            "under-frequency threshold window where automatic load-shedding begins, roughly how much "
            "Spanish generation dropped and over how many seconds before the French interconnectors "
            "tripped, and why does high inverter-based generation reduce rotational inertia (H)?"
        ),
        ground_truth=(
            "Continental Europe's synchronous grid runs at 50.0 Hz nominal (with ENTSO-E emergency "
            "under-frequency load-shedding beginning around 49.0 Hz). On April 28, 2025, Spain lost roughly "
            "15 GW of generation (~60% of national demand) within ~5 seconds following voltage/frequency "
            "instabilities, causing the AC interconnectors to France to trip/disconnect (~1.2–2 GW links), "
            "followed by rapid frequency collapse across Spain and Portugal. Standard grid-following "
            "solar/wind power electronics inverters lack physical spinning turbine mass, reducing system "
            "rotational inertia (H), which steepens the Rate of Change of Frequency (RoCoF) during faults."
        ),
        coverage_terms=("iberian", "april 28", "2025", "15 gw", "inertia", "50 hz"),
    ),
    WorldQuestion(
        qid="W7_ostrom_vs_hardin_commons",
        domain="Institutions, Game Theory & Economics",
        question=(
            "Why did Nobel laureate Elinor Ostrom demonstrate that Garrett Hardin's 1968 'Tragedy of "
            "the Commons' misdiagnosed unregulated open-access resources as managed commons, and what "
            "are at least 6 of Ostrom's 8 institutional design principles that allow communities to "
            "sustainably govern shared resources without privatization or top-down state control?"
        ),
        ground_truth=(
            "Hardin's pasture was an unowned, unregulated OPEN-ACCESS regime (no boundaries, no rules, "
            "no communication), whereas real historical commons have defined users and governance rules. "
            "Ostrom's 8 principles: (1) clearly defined user & resource boundaries, (2) rules tailored to "
            "local conditions & proportional costs/benefits, (3) collective-choice arrangements allowing "
            "users to modify rules, (4) accountable monitoring, (5) graduated sanctions, (6) rapid low-cost "
            "conflict resolution, (7) minimal governmental recognition of self-organization rights, "
            "(8) nested enterprises for larger systems."
        ),
        coverage_terms=("ostrom", "hardin", "open-access", "graduated sanctions", "nested enterprises"),
    ),
    WorldQuestion(
        qid="W8_haber_bosch_civilization",
        domain="Civilizational Energy & Material Pillars",
        question=(
            "In Vaclav Smil's synthesis of modern civilization's material basis, what are the typical "
            "operating pressures, temperatures, and catalyst of the Haber-Bosch ammonia process, "
            "roughly what percentage of all nitrogen atoms in human dietary protein today originates "
            "from Haber-Bosch synthesis, and roughly what share of global energy and global CO2 "
            "emissions does ammonia production consume?"
        ),
        ground_truth=(
            "Haber-Bosch operates at high pressure (~150–250 atm / 15–25 MPa, historically ~200 atm) and "
            "elevated temperature (~400–500°C) over a promoted iron catalyst reacting N2 + 3H2 -> 2NH3 "
            "(typically using methane steam-reforming H2). Roughly ~45–50% of all nitrogen in global human "
            "dietary protein/tissues comes from synthetic Haber-Bosch nitrogen, while ammonia synthesis "
            "accounts for ~1–2% of total global energy use and ~1.4–1.8% of global CO2 emissions."
        ),
        coverage_terms=("haber-bosch", "smil", "iron catalyst", "protein", "400", "200 atm"),
    ),
    WorldQuestion(
        qid="W9_jevons_khazzoom_brookes",
        domain="Energy Economics & Rebound Dynamics",
        question=(
            "What specific 19th-century historical paradox did William Stanley Jevons document in his "
            "1865 book The Coal Question, and what is the exact microeconomic price-elasticity condition "
            "required for an energy-efficiency gain to produce >100% rebound ('backfire'), known "
            "macroeconomically as the Khazzoom-Brookes postulate?"
        ),
        ground_truth=(
            "In 1865, Jevons observed that James Watt's steam engine drastically reduced coal required "
            "per unit of mechanical work compared to Newcomen's engine, yet making steam power vastly "
            "cheaper triggered industrial adoption that INCREASED Britain's total coal consumption. "
            "Microeconomically, >100% rebound ('backfire') occurs when the price elasticity of demand "
            "for the energy service is elastic: |epsilon| > 1 (or > 100% direct+indirect rebound). At "
            "macro scale, the Khazzoom-Brookes postulate argues cost-effective efficiency gains accelerate "
            "economic growth enough that economy-wide energy use rises above what it would otherwise be."
        ),
        coverage_terms=("jevons", "1865", "watt", "khazzoom-brookes", "elasticity", "backfire"),
    ),
    WorldQuestion(
        qid="W10_impedance_matching_3domains",
        domain="Cross-Domain Physics & Biological Design",
        question=(
            "What is the exact mathematical condition for maximum power transfer / zero wave reflection "
            "(impedance matching) between a source and load, and explain specifically how the exact "
            "same principle solves mismatch across three domains: (1) human middle-ear bones "
            "(approximate area ratio, lever gain, total pressure boost, and why ~99.9% would otherwise "
            "reflect), (2) RF coax transmission lines, and (3) bicycle gears / muscle physiology."
        ),
        ground_truth=(
            "Maximum power transfer / zero reflection requires conjugate impedance matching Z_L = Z_S* "
            "(or real R_L = R_S / Z_L = Z_0 on lossless lines). (1) Human ear: air's low acoustic impedance "
            "vs. fluid-filled cochlea would reflect ~99.9% (~30 dB loss); the middle ear bridges it via "
            "tympanic-membrane-to-oval-window area ratio (~17–20x) x malleus-incus lever (~1.3x) = ~22–26x "
            "total pressure amplification (~25–30 dB). (2) RF coax: matching load impedance to characteristic "
            "impedance Z_0 (e.g. 50 ohm = sqrt(L/C)) eliminates VSWR wave reflections back into the source. "
            "(3) Bicycle gearing transforms torque/cadence (N:1 ratio) so load mechanical impedance matches "
            "human muscle's peak force-velocity power band across changing road slopes/speeds."
        ),
        coverage_terms=("impedance matching", "cochlea", "oval window", "transmission line", "conjugate", "bicycle"),
    ),
]


def format_brief(brief: dict[str, Any]) -> tuple[str, int]:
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
    cmd = [LOCIRA_BIN]
    if project:
        cmd.extend(["--project", project])
    cmd.extend(["recall", query, "--json", "--budget", str(RECALL_BUDGET)])

    env = dict(os.environ)
    env["LOCIRA_HOME"] = MAIN_HOME

    t0 = time.monotonic()
    proc = subprocess.run(cmd, cwd="/tmp", env=env, capture_output=True, text=True, timeout=60, check=False)
    elapsed_ms = (time.monotonic() - t0) * 1000.0
    if proc.returncode != 0:
        err = (proc.stderr or proc.stdout or "").strip()
        raise RuntimeError(f"locira recall failed (rc={proc.returncode}, project={project}): {err}")

    brief = json.loads(proc.stdout)
    formatted, count = format_brief(brief)
    playbooks = brief.get("playbooks_and_rules") or []
    warnings = brief.get("warnings") or []
    memories = brief.get("memories") or []
    cross_refs = [p.get("name") for p in (brief.get("cross_project_refs") or []) if isinstance(p, dict)]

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
        "cross_project_refs": cross_refs,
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
    if memory_context:
        sys_msg = (
            "You are a first-principles polymath and systems scientist answering a rigorous technical "
            "and cross-disciplinary exam closed-book (no web search). Use both your general knowledge "
            "and any relevant verified facts in <locira-memory>. Be concise, precise, and give exact numbers.\n\n"
            f"<locira-memory>\n{memory_context}\n</locira-memory>"
        )
    else:
        sys_msg = (
            "You are a first-principles polymath and systems scientist answering a rigorous technical "
            "and cross-disciplinary exam closed-book (no web search). Be concise, precise, and give exact numbers."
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


def audit_world_db(subbrain_path: Path) -> tuple[dict[str, Any], set[str], set[str]]:
    db_path = subbrain_path / ".locira" / "memory.db"
    if not db_path.is_file():
        return {"db_path": str(db_path), "exists": False}, set(), set()

    conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    try:
        cur = conn.cursor()
        cols = {row["name"] for row in cur.execute("PRAGMA table_info(items)").fetchall()}
        where_active = "deleted_at IS NULL" if "deleted_at" in cols else "1=1"
        rows = cur.execute(
            f"SELECT uid, kind, brain_region, title, content FROM items WHERE {where_active}"
        ).fetchall()

        by_region: dict[str, int] = {}
        by_kind: dict[str, int] = {}
        active_uids: set[str] = set()
        active_titles: set[str] = set()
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
            docs.append((uid, kind, title, content))

        coverage: dict[str, Any] = {}
        for q in QUESTIONS:
            term_hits = {
                t: sum(1 for _, _, tt, cc in docs if t.lower() in tt.lower() or t.lower() in cc.lower())
                for t in q.coverage_terms
            }
            scored: list[tuple[int, str, str, str]] = []
            for uid, kind, title, content in docs:
                blob = f"{title}\n{content}".lower()
                h = sum(1 for t in q.coverage_terms if t.lower() in blob)
                if h >= 2:
                    scored.append((h, uid, kind, f"{title} :: {content[:200]}"))
            scored.sort(key=lambda x: x[0], reverse=True)
            coverage[q.qid] = {
                "term_hits": term_hits,
                "multi_term_matches": len(scored),
                "top_matches": [
                    {"term_hits": str(h), "uid": u, "kind": k, "snippet": s}
                    for h, u, k, s in scored[:5]
                ],
            }
        return (
            {
                "db_path": str(db_path),
                "exists": True,
                "active_items": len(rows),
                "by_region": by_region,
                "by_kind": by_kind,
                "question_coverage": coverage,
            },
            active_uids,
            active_titles,
        )
    finally:
        conn.close()


def main() -> int:
    ap = argparse.ArgumentParser(description="Closed-book A/B eval for 'How the World Works' brain.")
    ap.add_argument("--baseline-only", action="store_true", help="Run only the zero-memory Control baseline")
    ap.add_argument("--subbrain", default=DEFAULT_WORLD_SUBBRAIN, help="Path to World brain project dir")
    args = ap.parse_args()

    subbrain_path = Path(args.subbrain)
    if args.baseline_only:
        print(f"Running BASELINE-ONLY closed-book probe on {len(QUESTIONS)} World questions ({MODEL_ID})...")
        rows: list[dict[str, Any]] = []
        for idx, q in enumerate(QUESTIONS, start=1):
            print(f"[{idx}/{len(QUESTIONS)}] {q.qid} ({q.domain})")
            llm = query_llm(q.question, None)
            print(f"  control: {llm['latency_s']}s, finish={llm['finish_reason']}, chars={len(llm['content'])}, reason={llm['reasoning_chars']}")
            rows.append(
                {
                    "qid": q.qid,
                    "domain": q.domain,
                    "question": q.question,
                    "ground_truth": q.ground_truth,
                    "control": llm,
                }
            )
        out = {
            "generated_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
            "mode": "baseline_only",
            "model": MODEL_ID,
            "temperature": TEMPERATURE,
            "max_tokens": MAX_TOKENS,
            "results": rows,
        }
        BASELINE_PATH.write_text(json.dumps(out, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        print(f"\nSaved baseline probe to {BASELINE_PATH}")
        return 0

    db_audit, world_uids, world_titles = audit_world_db(subbrain_path)
    print(f"World DB exists={db_audit.get('exists')}, active={db_audit.get('active_items', 0)}")
    results: list[dict[str, Any]] = []
    for idx, q in enumerate(QUESTIONS, start=1):
        print(f"\n[{idx}/{len(QUESTIONS)}] {q.qid}")
        rec_main = run_recall(q.question, project=None)
        rec_world = run_recall(q.question, project=str(subbrain_path)) if db_audit.get("exists") else None
        ans_ctrl = query_llm(q.question, None)
        ans_main = query_llm(q.question, rec_main.get("formatted_context") or None)
        ans_world = (
            query_llm(q.question, rec_world.get("formatted_context") or None)
            if rec_world is not None
            else None
        )
        main_summoned = (
            "world" in (rec_main.get("cross_project_refs") or [])
            or any(u in world_uids for u in (rec_main.get("returned_uids") or []))
            or any(t in world_titles for t in (rec_main.get("returned_titles") or []))
        )
        print(f"  control={ans_ctrl['latency_s']}s/{len(ans_ctrl['content'])}c | main={ans_main['latency_s']}s/{len(ans_main['content'])}c (summoned={main_summoned})")
        results.append(
            {
                "qid": q.qid,
                "domain": q.domain,
                "question": q.question,
                "ground_truth": q.ground_truth,
                "db_coverage": (db_audit.get("question_coverage") or {}).get(q.qid),
                "conditions": {
                    "control": {"recall": None, "llm": ans_ctrl},
                    "main_brain": {"recall": rec_main, "world_summoned": main_summoned, "llm": ans_main},
                    "direct_world": {"recall": rec_world, "llm": ans_world},
                },
            }
        )

    scorecard = {
        "generated_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "config": {"model": MODEL_ID, "temperature": TEMPERATURE, "max_tokens": MAX_TOKENS, "subbrain": str(subbrain_path)},
        "world_db_summary": {k: v for k, v in db_audit.items() if k != "question_coverage"},
        "results": results,
    }
    SCORECARD_PATH.write_text(json.dumps(scorecard, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"\nSaved World A/B scorecard to {SCORECARD_PATH}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
