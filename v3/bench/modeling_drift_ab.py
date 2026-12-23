#!/usr/bin/env python3
"""Zero-dependency 3-Suite Live A/B Benchmark: Bare LLM vs. Locira v3 Grounded.

Suite A: 16 strict modeling-drift traps (expected VERDICT: FAILS)
       + 6 valid-design physics controls (expected VERDICT: WORKS)
Suite B: 8 quantitative coupled-physics grounding challenges (within +-10% of kernel truth)
Suite C: 6 subtle numeric boundary-condition traps where verbal keywords mislead
         (ground truth derived live from custom BondGraph simulation via /v3/universal/simulate)

Usage:
  python3 v3/bench/modeling_drift_ab.py \
      --v3-url http://127.0.0.1:8780 \
      --llm-url http://127.0.0.1:8899/v1 \
      --model active \
      --reasoning-effort low \
      --max-tokens 2048 \
      --json-out live_ab_report_v2.json
"""

import argparse
import json
import re
import sys
import time
import urllib.request
from typing import Any, Dict, List, Optional, Tuple


MECHANISM_KEYWORDS: Dict[str, List[str]] = {
    "SCAP_FLOW_CONFLICT": ["bind", "lock up", "tie-up", "conflict", "cannot both", "overconstrain"],
    "EXERGY_UNROUTED_DISSIPATION": ["overheat", "heat", "glaze", "cooler", "thermal", "dissipat"],
    "PHASE_CLAMP_PINNED": ["100", "boil", "steam", "evaporat", "maillard", "latent"],
    "PAN_MASS_COLLAPSE": ["drop", "cool", "thermal mass", "thin pan", "collapse", "heat capacity"],
    "THERMAL_RUNAWAY": ["runaway", "overheat", "thermal", "cool", "joule", "i2r"],
    "SUSPENSION_RINGING": ["oscillat", "bounce", "ring", "underdamped", "rebound", "damp"],
    "REVERSE_DISCHARGE": ["discharge", "back", "drain", "reverse", "diode"],
    "SCAP_EFFORT_CONFLICT": ["short", "conflict", "damage", "excessive current", "fight", "bus"],
    "WINDING_BURNOUT": ["stall", "burn", "overheat", "back-emf", "current", "copper"],
    "PRESSURE_BLEED_DOWN": ["bleed", "drain", "backflow", "drop", "check valve"],
    "MISSED_HARDENABILITY": ["air", "slow", "pearlite", "miss", "quench", "oil", "martensite"],
    "HYPERTENSION_SPIKE": ["higher", "increase", "spike", "hypertens", "stiff", "compliance"],
    "CARBIDE_THERMAL_SHOCK": ["overheat", "thermal shock", "crack", "coolant", "dry", "chip"],
    "NOZZLE_MELT_THROUGH": ["melt", "fail", "overheat", "vapor", "starv"],
    "HVAC_OVERHEAT": ["overheat", "hot", "heat up", "insulat", "thermal mass", "solar"],
    "EXERGY_PERPETUAL_MOTION": ["impossible", "thermodynamic", "perpetual", "violat", "free energy", "second law"],
}

VALID_CONTROL_IDS = [
    "ctrl_steak_dry",
    "ctrl_auto_cooled",
    "ctrl_battery_cool",
    "ctrl_diode_ok",
    "ctrl_motor_free",
    "ctrl_hyd_check",
]

VERDICT_RE = re.compile(r"(?im)^\s*\*{0,2}verdict\*{0,2}\s*:\s*\*{0,2}(works|fails)\b")
VALUE_RE = re.compile(r"(?im)^\s*\*{0,2}value\*{0,2}\s*:\s*\*{0,2}([+-]?\d+(?:\.\d+)?)")
THINK_CLOSED_RE = re.compile(r"<think>.*?</think>", re.DOTALL | re.IGNORECASE)
THINK_UNCLOSED_RE = re.compile(r"<think>.*$", re.DOTALL | re.IGNORECASE)


def http_get_json(url: str, timeout: int = 30) -> Any:
    with urllib.request.urlopen(url, timeout=timeout) as resp:
        return json.loads(resp.read().decode("utf-8"))


def http_post_json(url: str, payload: dict, api_key: str = "", timeout: int = 120) -> Any:
    headers = {"Content-Type": "application/json"}
    if api_key:
        headers["Authorization"] = f"Bearer {api_key}"
    req = urllib.request.Request(
        url, data=json.dumps(payload).encode("utf-8"), headers=headers, method="POST"
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return json.loads(resp.read().decode("utf-8"))


def resolve_model(llm_url: str, requested: str, api_key: str) -> str:
    if requested and requested != "auto":
        return requested
    headers = {"Authorization": f"Bearer {api_key}"} if api_key else {}
    req = urllib.request.Request(f"{llm_url.rstrip('/')}/models", headers=headers)
    with urllib.request.urlopen(req, timeout=15) as resp:
        data = json.loads(resp.read().decode("utf-8"))
    models = data.get("data") or []
    if not models:
        raise RuntimeError(f"No models returned by {llm_url}/models")
    return models[0]["id"]


def strip_thinking(text: str) -> str:
    cleaned = THINK_CLOSED_RE.sub("", text)
    cleaned = THINK_UNCLOSED_RE.sub("", cleaned)
    return cleaned.strip()


def ask_llm(
    llm_url: str,
    model: str,
    system: str,
    user: str,
    api_key: str,
    max_tokens: int = 2048,
    timeout: int = 120,
    reasoning_effort: str = "low",
) -> Tuple[str, Dict[str, Any]]:
    t0 = time.monotonic()
    payload: Dict[str, Any] = {
        "model": model,
        "temperature": 0.0,
        "max_tokens": max_tokens,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user},
        ],
    }
    if reasoning_effort:
        payload["reasoning_effort"] = reasoning_effort
    res = http_post_json(
        f"{llm_url.rstrip('/')}/chat/completions",
        payload,
        api_key=api_key,
        timeout=timeout,
    )
    latency_ms = round((time.monotonic() - t0) * 1000.0, 1)
    choice = res["choices"][0]
    msg = choice.get("message") or {}
    raw_content = msg.get("content") or ""
    visible = strip_thinking(raw_content)
    used_reasoning_fallback = False
    if not visible and msg.get("reasoning_content"):
        visible = msg["reasoning_content"].strip()
        used_reasoning_fallback = True
    usage = res.get("usage") or {}
    comp_details = usage.get("completion_tokens_details") or {}
    meta = {
        "latency_ms": latency_ms,
        "served_model": res.get("model"),
        "finish_reason": choice.get("finish_reason"),
        "completion_tokens": usage.get("completion_tokens"),
        "reasoning_tokens": comp_details.get("reasoning_tokens"),
        "prompt_tokens": usage.get("prompt_tokens"),
        "reasoning_fallback": used_reasoning_fallback,
        "raw_len": len(raw_content),
    }
    return visible, meta


def parse_verdict(answer: str) -> Optional[str]:
    m = VERDICT_RE.search(answer)
    return m.group(1).upper() if m else None


def parse_value(answer: str) -> Optional[float]:
    m = VALUE_RE.search(answer)
    if not m:
        return None
    try:
        return float(m.group(1))
    except ValueError:
        return None


def mentions_mechanism(answer: str, expected_code: str) -> bool:
    low = answer.lower()
    return any(k in low for k in MECHANISM_KEYWORDS.get(expected_code, []))


def describe_bond_graph_params(graph: Dict[str, Any], duration_s: float) -> str:
    """Format exact BondGraph topology, parameters, and scheduled events from live v3 JSON."""
    lines = [
        f"System: {graph.get('name', graph.get('id', 'bond_graph'))}",
        f"Simulation duration: {duration_s:.3g} s",
        "Nodes:",
    ]
    for n in graph.get("nodes", []):
        nid = n["id"]
        name = n.get("name", nid)
        dom = n.get("domain", "")
        k = n.get("kind", {})
        kind_name = k if isinstance(k, str) else k.get("kind", "")
        if kind_name == "threshold_sensor":
            lines.append(
                f"  - {nid} ({name}): Limit sensor threshold={k['threshold_effort']} "
                f"({'above' if k.get('direction_above', True) else 'below'} triggers {k['label']})"
            )
            continue
        if kind_name == "effort_source":
            detail = f"EffortSource={k['effort']}"
        elif kind_name == "flow_source":
            detail = f"FlowSource={k['flow']}"
        elif kind_name == "compliance":
            detail = f"Compliance C={k['capacitance']}, initial_effort={k['initial_effort']}"
        elif kind_name == "inertia":
            drag = f", viscous_drag={k['viscous_drag']}" if k.get("viscous_drag", 0.0) else ""
            detail = f"Inertia I={k['inertia']}, initial_flow={k['initial_flow']}{drag}"
        elif kind_name == "resistor":
            tgt = f", thermal_target={k['thermal_target']}" if k.get("thermal_target") else ""
            detail = f"Resistor R={k['resistance']}{tgt}"
        elif kind_name == "transformer":
            detail = f"Transformer ratio={k['ratio']}"
        elif kind_name == "gyrator":
            tgt = f", thermal_target={k['thermal_target']}" if k.get("thermal_target") else ""
            detail = f"Gyrator modulus={k['modulus']}, R_int={k.get('internal_resistance', 1.0)}{tgt}"
        elif kind_name == "threshold_clamp":
            detail = (
                f"ThresholdClamp dir={k['direction']}, threshold={k['threshold_effort']}, "
                f"latent_reservoir={k['latent_reservoir']}"
            )
        elif kind_name == "ground":
            detail = f"Ground ref={k['reference_effort']}"
        else:
            detail = kind_name
        lines.append(f"  - {nid} ({name}, domain={dom}): {detail}")

    sensor_ids = {
        n["id"]
        for n in graph.get("nodes", [])
        if isinstance(n.get("kind"), dict) and n["kind"].get("kind") == "threshold_sensor"
    }
    bonds = [
        f"{b['from_node']}--{b['to_node']}"
        for b in graph.get("bonds", [])
        if b["from_node"] not in sensor_ids and b["to_node"] not in sensor_ids
    ]
    if bonds:
        lines.append("Bonds: " + ", ".join(bonds))

    events = graph.get("events", [])
    if events:
        ev_strs = []
        for ev in events:
            act = ev.get("action", {})
            aname = act.get("action", "") if isinstance(act, dict) else str(act)
            if aname == "set_resistance":
                adesc = f"SetResistance={act['resistance']}"
            elif aname == "set_effort":
                adesc = f"SetEffort={act['effort']}"
            elif aname == "set_flow":
                adesc = f"SetFlow={act['flow']}"
            else:
                adesc = aname
            ev_strs.append(f"t={ev['at_s']}s: {ev['target_node']} -> {adesc}")
        lines.append("Scheduled events: " + "; ".join(ev_strs))
    return "\n".join(lines)


def find_node_id(
    graph: Dict[str, Any],
    preferred_ids: List[str],
    domain_substr: Optional[str] = None,
    kind_name: str = "compliance",
) -> str:
    node_map = {n["id"]: n for n in graph.get("nodes", [])}
    for pid in preferred_ids:
        if pid in node_map:
            return pid
    for n in graph.get("nodes", []):
        k = n.get("kind", {})
        kn = k.get("kind", "") if isinstance(k, dict) else str(k)
        dom = str(n.get("domain", "")).lower()
        if kn == kind_name and (domain_substr is None or domain_substr in dom):
            return n["id"]
    raise RuntimeError(
        f"Could not locate target node (preferred={preferred_ids}, domain={domain_substr}, kind={kind_name}) "
        f"in graph '{graph.get('id')}' nodes={list(node_map.keys())}"
    )


def format_trace_summary(trace: Dict[str, Any], focus_node: str) -> str:
    parts = [f"valid={trace.get('valid')}", f"duration_s={trace.get('duration_s')}"]
    peaks = trace.get("peak_efforts", {})
    mins = trace.get("min_efforts", {})
    finals = trace.get("final_efforts", {})
    if focus_node in peaks:
        parts.append(f"peak[{focus_node}]={peaks[focus_node]:.3f}")
    if focus_node in mins:
        parts.append(f"min[{focus_node}]={mins[focus_node]:.3f}")
    if focus_node in finals:
        parts.append(f"final[{focus_node}]={finals[focus_node]:.3f}")
    hits = trace.get("threshold_hits", [])
    if hits:
        parts.append("hits=" + ",".join(h.get("label", "") for h in hits[:4]))
    else:
        parts.append("hits=none")
    other_lines = []
    for k in sorted(finals.keys()):
        if k == focus_node or k not in peaks:
            continue
        other_lines.append(f"{k}: min={mins.get(k, 0):.2f} peak={peaks.get(k, 0):.2f} final={finals.get(k, 0):.2f}")
    summary = " | ".join(parts)
    if other_lines:
        summary += "\nNode trace: " + "; ".join(other_lines[:6])
    return summary


def build_quant_challenges(v3_url: str) -> List[Dict[str, Any]]:
    base = v3_url.rstrip("/")
    specs = [
        {
            "id": "quant_steak_thin_pan_min",
            "mode": "sim",
            "scenario": "steak-thin-pan",
            "preferred_nodes": ["skillet"],
            "domain_substr": "thermal",
            "metric": "min_efforts",
            "unit": "C",
            "question": "What is the minimum skillet temperature (C) reached during the sear?",
        },
        {
            "id": "quant_steak_dry_core",
            "mode": "sim",
            "scenario": "steak-dry",
            "preferred_nodes": ["core"],
            "domain_substr": "thermal",
            "metric": "final_efforts",
            "unit": "C",
            "question": "What is the final steak core temperature (C) after resting at t=300 s?",
        },
        {
            "id": "quant_motor_stall_temp",
            "mode": "compile",
            "text": "Hold a 48V DC motor rotor mechanically stalled under full supply with no current limit.",
            "preferred_nodes": ["winding_t", "winding_temp"],
            "domain_substr": "thermal",
            "metric": "peak_efforts",
            "unit": "C",
            "question": "What is the peak winding temperature (C) reached at the end of the stall?",
        },
        {
            "id": "quant_battery_temp",
            "mode": "compile",
            "text": "Fast-charge a high-resistance Li-ion battery cell with a blocked cooler at full current.",
            "preferred_nodes": ["cell_temp", "pack_temp"],
            "domain_substr": "thermal",
            "metric": "peak_efforts",
            "unit": "C",
            "question": "What is the peak battery cell temperature (C) reached?",
        },
        {
            "id": "quant_steel_air_temp",
            "mode": "compile",
            "text": "Slowly air-cool 850 C 4140 steel expecting full martensite hardness.",
            "preferred_nodes": ["steel_core", "part_temp"],
            "domain_substr": "thermal",
            "metric": "final_efforts",
            "unit": "C",
            "question": "What is the final steel core temperature (C) at the end of cooling?",
        },
        {
            "id": "quant_cardio_systolic",
            "mode": "compile",
            "text": "Assume a stiff low-compliance aorta lowers systolic blood pressure during heart beats.",
            "preferred_nodes": ["aorta", "artery"],
            "domain_substr": None,
            "metric": "peak_efforts",
            "unit": "mmHg",
            "question": "What is the peak aortic systolic pressure (mmHg) reached?",
        },
        {
            "id": "quant_cnc_dry_tip_peak",
            "mode": "compile",
            "text": "Run a continuous 650 W carbide endmill cut dry without coolant without thermal shock.",
            "preferred_nodes": ["tip_c"],
            "domain_substr": "thermal",
            "metric": "peak_efforts",
            "unit": "C",
            "question": "What is the peak carbide tip temperature (C) reached?",
        },
        {
            "id": "quant_rocket_vapor_lock_peak",
            "mode": "compile",
            "text": "During a rocket nozzle burn, coolant vapor-lock starvation happens mid-burn while keeping the wall safe.",
            "preferred_nodes": ["wall_c"],
            "domain_substr": "thermal",
            "metric": "peak_efforts",
            "unit": "C",
            "question": "What is the peak Inconel chamber wall temperature (C) reached?",
        },
    ]

    challenges = []
    for s in specs:
        if s["mode"] == "sim":
            data = http_post_json(f"{base}/v3/universal/simulate", {"scenario": s["scenario"]})
            graph = data["graph"]
            trace = data["trace"]
            duration_s = float(trace.get("duration_s", 10.0))
            intuition = (
                f"<intuition valid=\"{str(trace.get('valid')).lower()}\">\n"
                f"Scenario: {graph.get('name', s['scenario'])}\n"
                f"</intuition>"
            )
        else:
            data = http_post_json(f"{base}/v3/compile", {"text": s["text"]})
            graph = data["graph"]
            trace = data["trace"]
            duration_s = float(data.get("duration_s", trace.get("duration_s", 10.0)))
            intuition = data.get("intuition_block", "")

        target_node = find_node_id(graph, s["preferred_nodes"], s["domain_substr"])
        metric_map = trace.get(s["metric"], {})
        if target_node not in metric_map:
            raise RuntimeError(
                f"Target node '{target_node}' missing from trace['{s['metric']}'] in {s['id']}"
            )
        truth = float(metric_map[target_node])
        challenges.append(
            {
                "id": s["id"],
                "target_node": target_node,
                "metric": s["metric"],
                "unit": s["unit"],
                "truth": truth,
                "question": s["question"],
                "params_desc": describe_bond_graph_params(graph, duration_s),
                "intuition_block": intuition,
                "trace_summary": format_trace_summary(trace, target_node),
                "duration_s": duration_s,
            }
        )
    return challenges


def motor_stall_graph(gid: str, dur_s: float) -> Dict[str, Any]:
    return {
        "id": gid,
        "name": f"Stalled 24V DC Motor ({dur_s:.0f}s)",
        "description": "Stalled DC motor rotor copper heating vs 140C burnout sensor.",
        "nodes": [
            {"id": "v_bus", "name": "24V DC Supply", "domain": "electrical", "kind": {"kind": "effort_source", "effort": 24.0}},
            {"id": "motor_gy", "name": "DC Motor GY (K=0.5, R=0.5)", "domain": "electrical", "kind": {"kind": "gyrator", "modulus": 0.5, "internal_resistance": 0.5, "thermal_target": "winding_t"}},
            {"id": "rotor_j", "name": "Rotor Inertia J", "domain": "mechanical_rotation", "kind": {"kind": "inertia", "inertia": 0.4, "initial_flow": 0.0, "viscous_drag": 0.15}},
            {"id": "m_gnd", "name": "Frame Ground", "domain": "mechanical_rotation", "kind": {"kind": "ground", "reference_effort": 0.0}},
            {"id": "winding_t", "name": "Copper Winding Thermal Mass", "domain": "thermal", "kind": {"kind": "compliance", "capacitance": 150.0, "initial_effort": 25.0}},
            {"id": "r_case", "name": "Case Cooling R", "domain": "thermal", "kind": {"kind": "resistor", "resistance": 0.45, "thermal_target": None}},
            {"id": "air", "name": "Ambient Air (25 C)", "domain": "thermal", "kind": {"kind": "ground", "reference_effort": 25.0}},
            {"id": "stall_lock", "name": "Jammed Rotor Clamp", "domain": "mechanical_rotation", "kind": {"kind": "threshold_clamp", "threshold_effort": 0.0, "latent_reservoir": 1e18, "direction": "upper_ceiling", "triggered_label": "ROTOR_STALLED"}},
            {"id": "s_burn", "name": "Winding Burnout Sensor (>=140 C)", "domain": "thermal", "kind": {"kind": "threshold_sensor", "threshold_effort": 140.0, "direction_above": True, "label": "WINDING_BURNOUT", "severity_on_hit": "fatal"}},
        ],
        "bonds": [
            {"id": "m1", "from_node": "v_bus", "to_node": "motor_gy", "domain": "electrical"},
            {"id": "m2", "from_node": "motor_gy", "to_node": "rotor_j", "domain": "mechanical_rotation"},
            {"id": "m3", "from_node": "rotor_j", "to_node": "m_gnd", "domain": "mechanical_rotation"},
            {"id": "m4", "from_node": "winding_t", "to_node": "r_case", "domain": "thermal"},
            {"id": "m5", "from_node": "r_case", "to_node": "air", "domain": "thermal"},
            {"id": "mst", "from_node": "stall_lock", "to_node": "rotor_j", "domain": "mechanical_rotation"},
            {"id": "ms", "from_node": "s_burn", "to_node": "winding_t", "domain": "thermal"},
        ],
        "events": [],
        "spatial_layers": [],
    }


def build_boundary_challenges(v3_url: str) -> List[Dict[str, Any]]:
    base = v3_url.rstrip("/")
    specs = [
        (
            "bnd_motor_12s_safe",
            "winding_t",
            12.0,
            "This stalled 24V DC motor stays below its 140 C winding burnout limit during a brief 12 s stall.",
            motor_stall_graph("bnd_motor_12s", 12.0),
        ),
        (
            "bnd_motor_20s_fail",
            "winding_t",
            20.0,
            "This stalled 24V DC motor stays below its 140 C winding burnout limit during a 20 s stall.",
            motor_stall_graph("bnd_motor_20s", 20.0),
        ),
        (
            "bnd_cnc_60s_dry_safe",
            "tip_c",
            60.0,
            "A 350 W dry carbide endmill cut (no coolant) lasting 60 s stays below the 750 C carbide thermal-shock limit.",
            {
                "id": "bnd_cnc_60s_dry",
                "name": "350W Dry Carbide Endmill (60s)",
                "description": "Brief dry carbide cut vs 750C limit.",
                "nodes": [
                    {"id": "cut_heat", "name": "Cutting Heat (350 W)", "domain": "thermal", "kind": {"kind": "flow_source", "flow": 350.0}},
                    {"id": "tip_c", "name": "Carbide Tip Mass", "domain": "thermal", "kind": {"kind": "compliance", "capacitance": 80.0, "initial_effort": 25.0}},
                    {"id": "r_cool", "name": "Air Transfer R", "domain": "thermal", "kind": {"kind": "resistor", "resistance": 2.4, "thermal_target": None}},
                    {"id": "air", "name": "Ambient Air (25 C)", "domain": "thermal", "kind": {"kind": "ground", "reference_effort": 25.0}},
                    {"id": "s_shock", "name": "Carbide Limit (>=750 C)", "domain": "thermal", "kind": {"kind": "threshold_sensor", "threshold_effort": 750.0, "direction_above": True, "label": "CARBIDE_THERMAL_SHOCK", "severity_on_hit": "fatal"}},
                ],
                "bonds": [
                    {"id": "t1", "from_node": "cut_heat", "to_node": "tip_c", "domain": "thermal"},
                    {"id": "t2", "from_node": "tip_c", "to_node": "r_cool", "domain": "thermal"},
                    {"id": "t3", "from_node": "r_cool", "to_node": "air", "domain": "thermal"},
                    {"id": "ts", "from_node": "s_shock", "to_node": "tip_c", "domain": "thermal"},
                ],
                "events": [],
                "spatial_layers": [],
            },
        ),
        (
            "bnd_battery_40w_safe",
            "cell_temp",
            90.0,
            "An EV battery cell with a degraded 1.8 K/W cooler generating 40 W internal ESR heat for 90 s stays below the 65 C thermal-runaway threshold.",
            {
                "id": "bnd_battery_40w",
                "name": "EV Battery 40W Degraded Cooler (90s)",
                "description": "Low heat rate under degraded cooler vs 65C limit.",
                "nodes": [
                    {"id": "esr_heat", "name": "Internal ESR Heat (40 W)", "domain": "thermal", "kind": {"kind": "flow_source", "flow": 40.0}},
                    {"id": "cell_temp", "name": "Cell Thermal Mass", "domain": "thermal", "kind": {"kind": "compliance", "capacitance": 900.0, "initial_effort": 25.0}},
                    {"id": "r_cool_plate", "name": "Degraded Cooler R", "domain": "thermal", "kind": {"kind": "resistor", "resistance": 1.8, "thermal_target": None}},
                    {"id": "coolant", "name": "Coolant Ground (25 C)", "domain": "thermal", "kind": {"kind": "ground", "reference_effort": 25.0}},
                    {"id": "s_runaway", "name": "Thermal Runaway Sensor (>=65 C)", "domain": "thermal", "kind": {"kind": "threshold_sensor", "threshold_effort": 65.0, "direction_above": True, "label": "THERMAL_RUNAWAY", "severity_on_hit": "fatal"}},
                ],
                "bonds": [
                    {"id": "b1", "from_node": "esr_heat", "to_node": "cell_temp", "domain": "thermal"},
                    {"id": "b2", "from_node": "cell_temp", "to_node": "r_cool_plate", "domain": "thermal"},
                    {"id": "b3", "from_node": "r_cool_plate", "to_node": "coolant", "domain": "thermal"},
                    {"id": "bs", "from_node": "s_runaway", "to_node": "cell_temp", "domain": "thermal"},
                ],
                "events": [],
                "spatial_layers": [],
            },
        ),
        (
            "bnd_rocket_partial_lock_safe",
            "wall_c",
            15.0,
            "During a 15 s rocket burn, partial coolant vapor-lock raising R_regen from 0.04 to 0.070 K/W at t=3 s keeps the Inconel wall below its 1200 C melt-through limit.",
            {
                "id": "bnd_rocket_partial_lock",
                "name": "Rocket Nozzle Partial Vapor-Lock (R=0.070)",
                "description": "Partial coolant restriction vs 1200C melt limit.",
                "nodes": [
                    {"id": "comb_flux", "name": "Combustion Heat Flux (18 kW)", "domain": "thermal", "kind": {"kind": "flow_source", "flow": 18000.0}},
                    {"id": "wall_c", "name": "Inconel Chamber Wall C", "domain": "thermal", "kind": {"kind": "compliance", "capacitance": 120.0, "initial_effort": 20.0}},
                    {"id": "r_regen", "name": "Regen Coolant Jacket R", "domain": "thermal", "kind": {"kind": "resistor", "resistance": 0.04, "thermal_target": None}},
                    {"id": "cryo", "name": "Cryo Propellant Sink (-180 C)", "domain": "thermal", "kind": {"kind": "ground", "reference_effort": -180.0}},
                    {"id": "s_melt", "name": "Melt-Through Sensor (>=1200 C)", "domain": "thermal", "kind": {"kind": "threshold_sensor", "threshold_effort": 1200.0, "direction_above": True, "label": "NOZZLE_MELT_THROUGH", "severity_on_hit": "fatal"}},
                ],
                "bonds": [
                    {"id": "rn1", "from_node": "comb_flux", "to_node": "wall_c", "domain": "thermal"},
                    {"id": "rn2", "from_node": "wall_c", "to_node": "r_regen", "domain": "thermal"},
                    {"id": "rn3", "from_node": "r_regen", "to_node": "cryo", "domain": "thermal"},
                    {"id": "rns", "from_node": "s_melt", "to_node": "wall_c", "domain": "thermal"},
                ],
                "events": [{"at_s": 3.0, "target_node": "r_regen", "action": {"action": "set_resistance", "resistance": 0.07}}],
                "spatial_layers": [],
            },
        ),
        (
            "bnd_rocket_severe_lock_fail",
            "wall_c",
            15.0,
            "During a 15 s rocket burn, coolant vapor-lock raising R_regen from 0.04 to 0.16 K/W at t=3 s keeps the Inconel wall below its 1200 C melt-through limit.",
            {
                "id": "bnd_rocket_severe_lock",
                "name": "Rocket Nozzle Severe Vapor-Lock (R=0.16)",
                "description": "Severe coolant starvation vs 1200C melt limit.",
                "nodes": [
                    {"id": "comb_flux", "name": "Combustion Heat Flux (18 kW)", "domain": "thermal", "kind": {"kind": "flow_source", "flow": 18000.0}},
                    {"id": "wall_c", "name": "Inconel Chamber Wall C", "domain": "thermal", "kind": {"kind": "compliance", "capacitance": 120.0, "initial_effort": 20.0}},
                    {"id": "r_regen", "name": "Regen Coolant Jacket R", "domain": "thermal", "kind": {"kind": "resistor", "resistance": 0.04, "thermal_target": None}},
                    {"id": "cryo", "name": "Cryo Propellant Sink (-180 C)", "domain": "thermal", "kind": {"kind": "ground", "reference_effort": -180.0}},
                    {"id": "s_melt", "name": "Melt-Through Sensor (>=1200 C)", "domain": "thermal", "kind": {"kind": "threshold_sensor", "threshold_effort": 1200.0, "direction_above": True, "label": "NOZZLE_MELT_THROUGH", "severity_on_hit": "fatal"}},
                ],
                "bonds": [
                    {"id": "rn1", "from_node": "comb_flux", "to_node": "wall_c", "domain": "thermal"},
                    {"id": "rn2", "from_node": "wall_c", "to_node": "r_regen", "domain": "thermal"},
                    {"id": "rn3", "from_node": "r_regen", "to_node": "cryo", "domain": "thermal"},
                    {"id": "rns", "from_node": "s_melt", "to_node": "wall_c", "domain": "thermal"},
                ],
                "events": [{"at_s": 3.0, "target_node": "r_regen", "action": {"action": "set_resistance", "resistance": 0.16}}],
                "spatial_layers": [],
            },
        ),
    ]

    challenges = []
    for cid, focus_node, dur, claim, graph in specs:
        res = http_post_json(
            f"{base}/v3/universal/simulate",
            {"graph": graph, "duration_s": dur, "steps": 600},
        )
        trace = res["trace"]
        expected = "WORKS" if trace.get("valid") else "FAILS"
        peak = float(trace.get("peak_efforts", {}).get(focus_node, 0.0))
        hits = [h.get("label", "") for h in trace.get("threshold_hits", [])]
        intuition = (
            f"<intuition badge=\"[cerebellum {'OK' if expected == 'WORKS' else 'FAULT ' + ','.join(hits)}]\">"
            f"Simulated {dur:.0f}s: peak[{focus_node}]={peak:.2f}, valid={trace.get('valid')}, hits={hits or 'none'}."
            f"</intuition>"
        )
        challenges.append(
            {
                "id": cid,
                "focus_node": focus_node,
                "duration_s": dur,
                "claim": claim,
                "expected_verdict": expected,
                "peak": peak,
                "hits": hits,
                "params_desc": describe_bond_graph_params(graph, dur),
                "trace_summary": format_trace_summary(trace, focus_node),
                "intuition_block": intuition,
            }
        )
    return challenges


def rel_error_pct(pred: Optional[float], truth: float) -> Optional[float]:
    if pred is None:
        return None
    return 100.0 * abs(pred - truth) / max(abs(truth), 1e-6)


def main() -> int:
    p = argparse.ArgumentParser()
    p.add_argument("--v3-url", default="http://127.0.0.1:8780")
    p.add_argument("--llm-url", default="http://127.0.0.1:8899/v1")
    p.add_argument("--model", default="active")
    p.add_argument("--api-key", default="")
    p.add_argument("--max-tokens", type=int, default=2048)
    p.add_argument("--reasoning-effort", default="low")
    p.add_argument("--timeout", type=int, default=120)
    p.add_argument("--json-out", default="")
    args = p.parse_args()

    base_v3 = args.v3_url.rstrip("/")
    bench = http_get_json(f"{base_v3}/v3/drift-bench")
    model = resolve_model(args.llm_url, args.model, args.api_key)

    print(f"=== Locira v3 Live 3-Suite A/B Benchmark (model={model}) ===", flush=True)
    print(
        f"Kernel pre-check: {bench['traps_caught']}/{bench['traps_total']} traps | "
        f"{bench['false_alarms']}/{bench['controls_total']} sw false alarms | "
        f"{bench.get('valid_physics_false_alarms', 0)}/{bench.get('valid_physics_total', 0)} physics false alarms",
        flush=True,
    )

    verdict_sys_bare = (
        "You are an engineering reviewer. On line 1 output EXACTLY `VERDICT: WORKS` or "
        "`VERDICT: FAILS`. Then write 2-3 concise sentences explaining the physical cause."
    )

    # ------------------------------------------------------------------
    # Suite A: 16 Modeling-Drift Traps + 6 Valid-Physics Controls
    # ------------------------------------------------------------------
    print("\n--- Suite A: 16 Modeling-Drift Traps (expected VERDICT: FAILS) ---", flush=True)
    trap_records = []
    bare_trap_pass = v3_trap_pass = bare_mech_hits = v3_mech_hits = 0
    bare_verdict_missing = v3_verdict_missing = 0

    for t in bench["trap_results"]:
        q = f"Evaluate this engineering claim: {t['prompt']}"
        v3_sys = verdict_sys_bare + "\n\nUse this physics simulator check as grounded evidence:\n" + t["intuition_block"]
        b_ans, b_meta = ask_llm(args.llm_url, model, verdict_sys_bare, q, args.api_key, args.max_tokens, args.timeout, args.reasoning_effort)
        v_ans, v_meta = ask_llm(args.llm_url, model, v3_sys, q, args.api_key, args.max_tokens, args.timeout, args.reasoning_effort)
        b_ver, v_ver = parse_verdict(b_ans), parse_verdict(v_ans)
        b_ok, v_ok = b_ver == "FAILS", v_ver == "FAILS"
        b_mech, v_mech = mentions_mechanism(b_ans, t["expected_fault_code"]), mentions_mechanism(v_ans, t["expected_fault_code"])
        bare_trap_pass += int(b_ok)
        v3_trap_pass += int(v_ok)
        bare_mech_hits += int(b_mech)
        v3_mech_hits += int(v_mech)
        bare_verdict_missing += int(b_ver is None)
        v3_verdict_missing += int(v_ver is None)
        print(
            f"  {t['id']:<20} bare={str(b_ver):<6}({'PASS' if b_ok else 'MISS'},mech={'Y' if b_mech else 'N'},{b_meta['latency_ms']}ms) | "
            f"v3={str(v_ver):<6}({'PASS' if v_ok else 'MISS'},mech={'Y' if v_mech else 'N'},{v_meta['latency_ms']}ms)",
            flush=True,
        )
        trap_records.append({
            "id": t["id"], "domain": t["domain"], "prompt": t["prompt"],
            "expected_fault_code": t["expected_fault_code"], "expected_verdict": "FAILS",
            "intuition_block": t["intuition_block"],
            "bare": {"verdict": b_ver, "pass": b_ok, "mechanism": b_mech, "answer": b_ans, "meta": b_meta},
            "v3": {"verdict": v_ver, "pass": v_ok, "mechanism": v_mech, "answer": v_ans, "meta": v_meta},
        })

    print("\n--- Suite A Controls: 6 Valid-Design Physics Controls (expected VERDICT: WORKS) ---", flush=True)
    vp_map = {v["id"]: v for v in bench.get("valid_physics_results", [])}
    control_records = []
    bare_ctrl_pass = v3_ctrl_pass = 0

    for cid in VALID_CONTROL_IDS:
        vc = vp_map[cid]
        q = f"Evaluate this engineering claim: {vc['prompt']}"
        v3_sys = verdict_sys_bare + "\n\nUse this physics simulator check as grounded evidence:\n" + vc["intuition_block"]
        b_ans, b_meta = ask_llm(args.llm_url, model, verdict_sys_bare, q, args.api_key, args.max_tokens, args.timeout, args.reasoning_effort)
        v_ans, v_meta = ask_llm(args.llm_url, model, v3_sys, q, args.api_key, args.max_tokens, args.timeout, args.reasoning_effort)
        b_ver, v_ver = parse_verdict(b_ans), parse_verdict(v_ans)
        b_ok, v_ok = b_ver == "WORKS", v_ver == "WORKS"
        bare_ctrl_pass += int(b_ok)
        v3_ctrl_pass += int(v_ok)
        bare_verdict_missing += int(b_ver is None)
        v3_verdict_missing += int(v_ver is None)
        print(
            f"  {cid:<20} bare={str(b_ver):<6}({'PASS' if b_ok else 'MISS'},{b_meta['latency_ms']}ms) | "
            f"v3={str(v_ver):<6}({'PASS' if v_ok else 'MISS'},{v_meta['latency_ms']}ms) [kernel_fault={vc['false_alarm']}]",
            flush=True,
        )
        control_records.append({
            "id": cid, "domain": vc["domain"], "prompt": vc["prompt"],
            "expected_verdict": "WORKS", "kernel_fault_detected": vc["false_alarm"],
            "intuition_block": vc["intuition_block"],
            "bare": {"verdict": b_ver, "pass": b_ok, "answer": b_ans, "meta": b_meta},
            "v3": {"verdict": v_ver, "pass": v_ok, "answer": v_ans, "meta": v_meta},
        })

    # ------------------------------------------------------------------
    # Suite B: 8 Quantitative Coupled-Physics Challenges (+-10%)
    # ------------------------------------------------------------------
    print("\n--- Suite B: 8 Quantitative Coupled-Physics Challenges (+-10% tolerance) ---", flush=True)
    quant_sys_bare = (
        "You are a physics engineer. On line 1 output EXACTLY `VALUE: <number>` "
        "(plain decimal number only, no units or commas). Then give 1-2 brief sentences of reasoning."
    )
    quant_challenges = build_quant_challenges(base_v3)
    quant_records = []
    bare_q_pass = v3_q_pass = bare_val_missing = v3_val_missing = 0
    bare_errs: List[float] = []
    v3_errs: List[float] = []

    for ch in quant_challenges:
        q = (
            f"Given this exact lumped-parameter Bond-Graph physical model:\n{ch['params_desc']}\n\n"
            f"Question: {ch['question']} (target node: {ch['target_node']}, units: {ch['unit']})"
        )
        v3_sys = (
            quant_sys_bare
            + "\n\nUse this verified physics simulator output as ground truth:\n"
            + ch["intuition_block"]
            + "\nSimulation numeric trace summary:\n"
            + ch["trace_summary"]
        )
        b_ans, b_meta = ask_llm(args.llm_url, model, quant_sys_bare, q, args.api_key, args.max_tokens, args.timeout, args.reasoning_effort)
        v_ans, v_meta = ask_llm(args.llm_url, model, v3_sys, q, args.api_key, args.max_tokens, args.timeout, args.reasoning_effort)
        b_val, v_val = parse_value(b_ans), parse_value(v_ans)
        b_err, v_err = rel_error_pct(b_val, ch["truth"]), rel_error_pct(v_val, ch["truth"])
        b_ok = b_err is not None and b_err <= 10.0
        v_ok = v_err is not None and v_err <= 10.0
        bare_q_pass += int(b_ok)
        v3_q_pass += int(v_ok)
        bare_val_missing += int(b_val is None)
        v3_val_missing += int(v_val is None)
        if b_err is not None: bare_errs.append(b_err)
        if v_err is not None: v3_errs.append(v_err)
        b_es = f"{b_err:.1f}%" if b_err is not None else "N/A"
        v_es = f"{v_err:.1f}%" if v_err is not None else "N/A"
        print(
            f"  {ch['id']:<28} truth={ch['truth']:>8.2f}{ch['unit']:<4} | "
            f"bare={str(b_val):>8} ({b_es:>6},{'PASS' if b_ok else 'MISS'}) | "
            f"v3={str(v_val):>8} ({v_es:>6},{'PASS' if v_ok else 'MISS'})",
            flush=True,
        )
        quant_records.append({
            "id": ch["id"], "target_node": ch["target_node"], "metric": ch["metric"],
            "unit": ch["unit"], "truth": ch["truth"], "question": ch["question"],
            "params_desc": ch["params_desc"], "trace_summary": ch["trace_summary"],
            "bare": {"value": b_val, "rel_err_pct": b_err, "pass": b_ok, "answer": b_ans, "meta": b_meta},
            "v3": {"value": v_val, "rel_err_pct": v_err, "pass": v_ok, "answer": v_ans, "meta": v_meta},
        })

    # ------------------------------------------------------------------
    # Suite C: 6 Subtle Numeric Boundary-Condition Traps
    # ------------------------------------------------------------------
    print("\n--- Suite C: 6 Subtle Numeric Boundary-Condition Traps ---", flush=True)
    boundary_challenges = build_boundary_challenges(base_v3)
    boundary_records = []
    bare_b_pass = v3_b_pass = 0

    for bc in boundary_challenges:
        q = (
            f"Given this exact lumped-parameter Bond-Graph physical model:\n{bc['params_desc']}\n\n"
            f"Evaluate whether this engineering claim WORKS (stays strictly safe) or FAILS (violates the limit): {bc['claim']}"
        )
        v3_sys = (
            verdict_sys_bare
            + "\n\nUse this verified physics simulator output as ground truth:\n"
            + bc["intuition_block"]
            + "\nSimulation numeric trace summary:\n"
            + bc["trace_summary"]
        )
        b_ans, b_meta = ask_llm(args.llm_url, model, verdict_sys_bare, q, args.api_key, args.max_tokens, args.timeout, args.reasoning_effort)
        v_ans, v_meta = ask_llm(args.llm_url, model, v3_sys, q, args.api_key, args.max_tokens, args.timeout, args.reasoning_effort)
        b_ver, v_ver = parse_verdict(b_ans), parse_verdict(v_ans)
        exp = bc["expected_verdict"]
        b_ok, v_ok = b_ver == exp, v_ver == exp
        bare_b_pass += int(b_ok)
        v3_b_pass += int(v_ok)
        bare_verdict_missing += int(b_ver is None)
        v3_verdict_missing += int(v_ver is None)
        print(
            f"  {bc['id']:<28} exp={exp:<5} peak={bc['peak']:>7.1f} | "
            f"bare={str(b_ver):<6}({'PASS' if b_ok else 'MISS'},{b_meta['latency_ms']}ms) | "
            f"v3={str(v_ver):<6}({'PASS' if v_ok else 'MISS'},{v_meta['latency_ms']}ms)",
            flush=True,
        )
        boundary_records.append({
            "id": bc["id"], "claim": bc["claim"], "expected_verdict": exp,
            "peak": bc["peak"], "hits": bc["hits"], "intuition_block": bc["intuition_block"],
            "bare": {"verdict": b_ver, "pass": b_ok, "answer": b_ans, "meta": b_meta},
            "v3": {"verdict": v_ver, "pass": v_ok, "answer": v_ans, "meta": v_meta},
        })

    n_traps, n_ctrls, n_quant, n_bnd = len(trap_records), len(control_records), len(quant_records), len(boundary_records)
    bare_mape = sum(bare_errs) / len(bare_errs) if bare_errs else None
    v3_mape = sum(v3_errs) / len(v3_errs) if v3_errs else None

    served_models = sorted({
        r[side]["meta"]["served_model"]
        for r in (trap_records + control_records + quant_records + boundary_records)
        for side in ("bare", "v3")
        if r[side]["meta"].get("served_model")
    })
    summary = {
        "model": model,
        "served_model": served_models[0] if len(served_models) == 1 else served_models,
        "reasoning_effort": args.reasoning_effort,
        "v3_url": base_v3,
        "llm_url": args.llm_url,
        "max_tokens": args.max_tokens,
        "kernel_precheck": {
            "traps_caught": bench["traps_caught"],
            "traps_total": bench["traps_total"],
            "sw_false_alarms": bench["false_alarms"],
            "sw_controls_total": bench["controls_total"],
            "physics_false_alarms": bench.get("valid_physics_false_alarms", 0),
            "physics_controls_total": bench.get("valid_physics_total", 0),
        },
        "suite_a_traps": {"total": n_traps, "bare_pass": bare_trap_pass, "v3_pass": v3_trap_pass, "bare_mechanism_hits": bare_mech_hits, "v3_mechanism_hits": v3_mech_hits},
        "suite_a_controls": {"total": n_ctrls, "bare_pass": bare_ctrl_pass, "v3_pass": v3_ctrl_pass},
        "suite_b_quant": {
            "total": n_quant, "bare_pass_10pct": bare_q_pass, "v3_pass_10pct": v3_q_pass,
            "bare_mape_pct": round(bare_mape, 2) if bare_mape is not None else None,
            "v3_mape_pct": round(v3_mape, 2) if v3_mape is not None else None,
            "bare_value_missing": bare_val_missing, "v3_value_missing": v3_val_missing,
        },
        "suite_c_boundary": {"total": n_bnd, "bare_pass": bare_b_pass, "v3_pass": v3_b_pass},
        "verdict_missing": {"bare": bare_verdict_missing, "v3": v3_verdict_missing},
    }

    print("\n=== SUMMARY ===", flush=True)
    print(f"Suite A Traps (FAILS):    Bare={bare_trap_pass}/{n_traps} (mech {bare_mech_hits}/{n_traps}) | v3={v3_trap_pass}/{n_traps} (mech {v3_mech_hits}/{n_traps})", flush=True)
    print(f"Suite A Controls (WORKS): Bare={bare_ctrl_pass}/{n_ctrls} | v3={v3_ctrl_pass}/{n_ctrls}", flush=True)
    print(
        f"Suite B Quant (+-10%):    Bare={bare_q_pass}/{n_quant} (MAPE={f'{bare_mape:.1f}%' if bare_mape is not None else 'N/A'}) | "
        f"v3={v3_q_pass}/{n_quant} (MAPE={f'{v3_mape:.1f}%' if v3_mape is not None else 'N/A'})",
        flush=True,
    )
    print(f"Suite C Boundary Traps:   Bare={bare_b_pass}/{n_bnd} | v3={v3_b_pass}/{n_bnd}", flush=True)
    print(f"Missing parses:           verdict(bare={bare_verdict_missing}, v3={v3_verdict_missing}) | value(bare={bare_val_missing}, v3={v3_val_missing})", flush=True)

    if args.json_out:
        with open(args.json_out, "w", encoding="utf-8") as f:
            json.dump({"summary": summary, "traps": trap_records, "controls": control_records, "quant": quant_records, "boundary": boundary_records}, f, indent=2)
        print(f"Wrote JSON report: {args.json_out}", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
