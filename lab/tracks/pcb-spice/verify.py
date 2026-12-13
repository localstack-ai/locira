#!/usr/bin/env python3
"""Deterministic 3-stage Coupled SPICE + KiCad PCB verifier.

Stage 1: Parse `.subckt dut` in `circuit.cir`, enforce anti-cheat rules, and run
         `ngspice -b` against hidden testbenches & numeric specs.
Stage 2: Prove exact electrical netlist equivalence between `circuit.cir` and
         `board.kicad_pcb` (components, directional pin orders, external ports).
Stage 3: Run headless `kicad-cli pcb drc --format json --severity-all` and verify
         physical DFM rules (board size, edge clearance, trace widths, copper
         zones, decoupling proximity, differential pair matching, creepage
         keepouts, hot-loop bounding boxes, and layer stackup).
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
from collections import defaultdict
from pathlib import Path
from typing import Any

MODELS_LIB = """* Shared Standard SPICE Device Library (pcb-spice)
.model D1N4148 D(IS=2.52e-9 RS=0.568 N=1.752 CJO=4e-12 TT=20e-9 BV=100 IBV=100e-6)
.model D1N5819 D(IS=3e-5 RS=0.08 N=1.08 CJO=110e-12 BV=40 IBV=1e-3)
.model DZ5V1 D(IS=1e-11 RS=5 N=1.1 BV=5.1 IBV=5e-3)
.model DZ3V3 D(IS=1e-11 RS=8 N=1.1 BV=3.3 IBV=5e-3)
.model Q2N2222 NPN(IS=1.43e-14 BF=200 VAF=74 IKF=0.28 RB=10 RC=1 RE=0.5 CJE=22e-12 CJC=8e-12 TF=0.4e-9)
.model Q2N2907 PNP(IS=1.43e-14 BF=200 VAF=74 IKF=0.28 RB=10 RC=1 RE=0.5 CJE=22e-12 CJC=8e-12 TF=0.4e-9)
.model MN_PWR NMOS(LEVEL=1 VTO=1.6 KP=2.0 RD=0.08 RS=0.02 CBD=200e-12 CBS=200e-12)

.subckt OPAMP_STD inp inn vcc vee out
Rin inp inn 10Meg
Bgain 0 n1 I = 0.04 * tanh(1.25 * (v(inp) - v(inn)))
Rpole n1 0 1Meg
Cpole n1 0 15.915n
Dcl1 n1 vcc D1N4148
Dcl2 vee n1 D1N4148
Bclip n2 0 V = 0.5*(v(vcc)+v(vee)) + max(0.1, 0.5*(v(vcc)-v(vee))-0.05) * tanh(2.0 * (v(n1) - 0.5*(v(vcc)+v(vee))) / max(0.1, 0.5*(v(vcc)-v(vee))-0.05))
Rout n2 out 75
.ends
"""

ALLOWED_DIODE_MODELS = {"D1N4148", "D1N5819", "DZ5V1", "DZ3V3"}
ALLOWED_BJT_MODELS = {"Q2N2222", "Q2N2907"}
ALLOWED_MOS_MODELS = {"MN_PWR"}
ALLOWED_SUBCKTS = {"OPAMP_STD"}

FORBIDDEN_SPICE_PREFIXES = ("B", "E", "F", "G", "H", "S", "W", "K", "T", "O", "U")

SPICE_SUFFIXES = {
    "t": 1e12,
    "g": 1e9,
    "meg": 1e6,
    "k": 1e3,
    "m": 1e-3,
    "u": 1e-6,
    "n": 1e-9,
    "p": 1e-12,
    "f": 1e-15,
}

_VAL_RE = re.compile(r"^\s*([+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?)\s*(meg|[tgkmunpf])?(?:[a-zA-Z]*)\s*$", re.I)


def parse_spice_value(tok: str) -> float | None:
    m = _VAL_RE.match(tok.strip())
    if not m:
        return None
    base = float(m.group(1))
    suf = (m.group(2) or "").lower()
    return base * SPICE_SUFFIXES.get(suf, 1.0)


def preprocess_spice_lines(src: str) -> list[str]:
    """Strip comments and join `+` continuation lines."""
    logical: list[str] = []
    for raw_line in src.splitlines():
        line = raw_line.strip()
        if not line or line.startswith("*"):
            continue
        # Strip inline semicolon comments outside quotes
        if ";" in line:
            line = line.split(";", 1)[0].strip()
        if not line:
            continue
        if line.startswith("+"):
            cont = line[1:].strip()
            if logical:
                logical[-1] = logical[-1] + " " + cont
            else:
                logical.append(cont)
        else:
            logical.append(line)
    return logical


def extract_subckt_dut(lines: list[str], expected_ports: list[str], allow_internal_sources: bool = False) -> tuple[list[dict[str, Any]], str]:
    """Parse `.subckt dut ... .ends` and enforce anti-cheat rules."""
    in_dut = False
    found_dut = False
    found_ends = False
    dut_lines: list[str] = []
    dut_ports: list[str] = []

    for ln in lines:
        low = ln.lower()
        toks = ln.split()
        if not toks:
            continue
        cmd = toks[0].lower()
        if cmd == ".subckt":
            if len(toks) >= 2 and toks[1].lower() == "dut":
                if found_dut:
                    raise ValueError("Multiple `.subckt dut` definitions are not allowed")
                found_dut = True
                in_dut = True
                dut_ports = [p.upper() for p in toks[2:]]
                dut_lines.append(ln)
                continue
            elif in_dut:
                raise ValueError("Nested `.subckt` inside `dut` is forbidden")
        elif cmd == ".ends" and in_dut:
            in_dut = False
            found_ends = True
            dut_lines.append(ln)
            continue

        if in_dut:
            if cmd in (".control", ".endc", ".end", ".include", ".lib", ".model", ".func", ".global", ".ic"):
                raise ValueError(f"Directive `{toks[0]}` inside `.subckt dut` is forbidden")
            if cmd.startswith(".") and cmd != ".param":
                raise ValueError(f"Unsupported directive `{toks[0]}` inside `.subckt dut`")
            dut_lines.append(ln)

    if not found_dut:
        raise ValueError("Missing `.subckt dut ...` in circuit.cir")
    if not found_ends:
        raise ValueError("Missing `.ends` for `.subckt dut` in circuit.cir")

    exp_up = [p.upper() for p in expected_ports]
    if dut_ports != exp_up:
        raise ValueError(f"`.subckt dut` ports {dut_ports} do not match required {exp_up}")

    components: list[dict[str, Any]] = []
    seen_refs: set[str] = set()

    for ln in dut_lines[1:-1]:
        toks = ln.split()
        if not toks or toks[0].startswith("."):
            continue
        ref = toks[0].upper()
        prefix = ref[0]
        if prefix in FORBIDDEN_SPICE_PREFIXES:
            raise ValueError(f"Forbidden behavioral/controlled element `{ref}` inside `.subckt dut`")
        if prefix in ("V", "I") and not allow_internal_sources:
            raise ValueError(f"Independent source `{ref}` inside `.subckt dut` is forbidden")
        if ref in seen_refs:
            raise ValueError(f"Duplicate component reference `{ref}` in `.subckt dut`")
        seen_refs.add(ref)

        if prefix in ("R", "C", "L"):
            if len(toks) < 4:
                raise ValueError(f"Malformed passive `{ln}`")
            n1, n2 = toks[1].upper(), toks[2].upper()
            val = parse_spice_value(toks[3])
            if val is None or val <= 0:
                raise ValueError(f"Invalid or non-numeric component value in `{ln}` (use explicit engineering units like 10k, 100n, 4.7u)")
            if prefix == "R" and not (0.1 <= val <= 10e6):
                raise ValueError(f"Resistor `{ref}` value {val} out of realistic range [0.1, 10Meg]")
            if prefix == "C" and not (1e-12 <= val <= 10e-3):
                raise ValueError(f"Capacitor `{ref}` value {val} out of realistic range [1p, 10m]")
            if prefix == "L" and not (10e-9 <= val <= 100e-3):
                raise ValueError(f"Inductor `{ref}` value {val} out of realistic range [10n, 100m]")
            components.append({
                "ref": ref,
                "prefix": prefix,
                "pins": [n1, n2],
                "symmetric": True,
                "model": prefix,
                "value": val,
            })
        elif prefix == "D":
            if len(toks) < 4:
                raise ValueError(f"Malformed diode `{ln}`")
            n1, n2, mdl = toks[1].upper(), toks[2].upper(), toks[3].upper()
            if mdl not in ALLOWED_DIODE_MODELS:
                raise ValueError(f"Diode `{ref}` uses unknown model `{mdl}`; allowed: {sorted(ALLOWED_DIODE_MODELS)}")
            components.append({
                "ref": ref,
                "prefix": "D",
                "pins": [n1, n2],
                "symmetric": False,
                "model": mdl,
            })
        elif prefix == "Q":
            if len(toks) < 5:
                raise ValueError(f"Malformed BJT `{ln}` (expected `Q* c b e model`)")
            c, b, e, mdl = toks[1].upper(), toks[2].upper(), toks[3].upper(), toks[4].upper()
            if mdl not in ALLOWED_BJT_MODELS:
                raise ValueError(f"BJT `{ref}` uses unknown model `{mdl}`; allowed: {sorted(ALLOWED_BJT_MODELS)}")
            components.append({
                "ref": ref,
                "prefix": "Q",
                "pins": [c, b, e],
                "symmetric": False,
                "model": mdl,
            })
        elif prefix == "M":
            if len(toks) < 6:
                raise ValueError(f"Malformed MOSFET `{ln}` (expected `M* d g s b model`)")
            d, g, s, b, mdl = toks[1].upper(), toks[2].upper(), toks[3].upper(), toks[4].upper(), toks[5].upper()
            if mdl not in ALLOWED_MOS_MODELS:
                raise ValueError(f"MOSFET `{ref}` uses unknown model `{mdl}`; allowed: {sorted(ALLOWED_MOS_MODELS)}")
            components.append({
                "ref": ref,
                "prefix": "M",
                "pins": [d, g, s],
                "bulk": b,
                "symmetric": False,
                "model": mdl,
            })
        elif prefix == "X":
            if len(toks) < 7:
                raise ValueError(f"Malformed subcircuit `{ln}` (expected `X* inp inn vcc vee out OPAMP_STD`)")
            mdl = toks[6].upper()
            if mdl not in ALLOWED_SUBCKTS:
                raise ValueError(f"Subcircuit `{ref}` uses unknown model `{mdl}`; allowed: {sorted(ALLOWED_SUBCKTS)}")
            pins = [p.upper() for p in toks[1:6]]
            components.append({
                "ref": ref,
                "prefix": "X",
                "pins": pins,
                "symmetric": False,
                "model": mdl,
            })
        else:
            raise ValueError(f"Unsupported element `{ref}` in `.subckt dut`")

    return components, "\n".join(dut_lines)


def run_spice_verification(dut_src: str, components: list[dict[str, Any]], spec: dict[str, Any], workdir: Path) -> tuple[bool, bool, str]:
    min_c = int(spec.get("min_components", 1))
    max_c = int(spec.get("max_components", 100))
    if not (min_c <= len(components) <= max_c):
        return False, False, f"Component count {len(components)} outside required [{min_c}, {max_c}]"

    present_prefixes = {c["prefix"] for c in components}
    for req_p in spec.get("required_prefixes", []):
        if req_p.upper() not in present_prefixes:
            return False, False, f"Circuit missing required component type `{req_p}`"

    present_models = {c["model"] for c in components}
    for req_m in spec.get("required_models", []):
        if req_m.upper() not in present_models:
            return False, False, f"Circuit missing required device model `{req_m}`"

    tb_cir = MODELS_LIB + "\n" + dut_src + "\n" + spec["testbench"] + "\n"
    tb_path = workdir / "_verify_tb.cir"
    tb_path.write_text(tb_cir, encoding="utf-8")
    try:
        p = subprocess.run(["ngspice", "-b", tb_path.name], cwd=str(workdir), capture_output=True, text=True, timeout=30)
    except subprocess.TimeoutExpired:
        return False, False, "ngspice simulation timed out after 30s"
    finally:
        if tb_path.exists():
            tb_path.unlink()

    combined = (p.stdout or "") + "\n" + (p.stderr or "")
    if p.returncode != 0:
        err_lines = [ln for ln in combined.splitlines() if "error" in ln.lower() or "fatal" in ln.lower() or "abort" in ln.lower()]
        msg = "\n".join(err_lines[:10]) or "\n".join(combined.splitlines()[-12:])
        return False, False, f"ngspice error (exit {p.returncode}): {msg}"

    # Also check fatal ngspice stderr lines even if returncode==0
    if re.search(r"(?im)^(Error:|Fatal error|doAnalyses: .*aborted|run simulation\(s\) aborted)", combined):
        err_lines = [ln for ln in combined.splitlines() if re.search(r"error|fatal|aborted", ln, re.I)]
        return False, False, "ngspice simulation failed: " + " | ".join(err_lines[:6])

    metrics: dict[str, float] = {}
    for ln in combined.splitlines():
        m = re.match(r"^\s*METRIC\s+(\S+)\s+([+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?|nan|inf|-inf)\s*$", ln, re.I)
        if m:
            val_s = m.group(2).lower()
            if val_s in ("nan", "inf", "-inf"):
                return True, False, f"SPICE metric `{m.group(1)}` evaluated to `{val_s}`"
            metrics[m.group(1)] = float(val_s)
        m_thd = re.search(r"(?:Total Harmonic Distortion|THD)\s*[:=]\s*([+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?)\s*%?", ln, re.I)
        if m_thd:
            metrics["thd_pct"] = float(m_thd.group(1))

    failures: list[str] = []
    for chk in spec.get("checks", []):
        name = chk["metric"]
        if name not in metrics:
            failures.append(f"Missing SPICE metric `{name}` (measurement failed or did not converge)")
            continue
        val = metrics[name]
        if "min" in chk and val < float(chk["min"]):
            failures.append(f"SPICE `{name}` = {val:.6g} < min {chk['min']}")
        if "max" in chk and val > float(chk["max"]):
            failures.append(f"SPICE `{name}` = {val:.6g} > max {chk['max']}")
        if "target" in chk:
            tgt = float(chk["target"])
            if "abs_tol" in chk and abs(val - tgt) > float(chk["abs_tol"]):
                failures.append(f"SPICE `{name}` = {val:.6g} outside {tgt} +/- {chk['abs_tol']}")
            if "rel_tol" in chk and abs(val - tgt) > abs(tgt) * float(chk["rel_tol"]):
                failures.append(f"SPICE `{name}` = {val:.6g} outside {tgt} +/- {chk['rel_tol']*100:.1f}%")

    if failures:
        return True, False, "; ".join(failures)
    return True, True, ""


# -------------------- KiCad S-Expression Parser --------------------

def parse_sexpr(text: str) -> list[Any]:
    tokens: list[str] = []
    i = 0
    n = len(text)
    while i < n:
        ch = text[i]
        if ch.isspace():
            i += 1
        elif ch in ("(", ")"):
            tokens.append(ch)
            i += 1
        elif ch == '"':
            j = i + 1
            buf: list[str] = []
            while j < n:
                c = text[j]
                if c == "\\" and j + 1 < n:
                    buf.append(text[j + 1])
                    j += 2
                elif c == '"':
                    j += 1
                    break
                else:
                    buf.append(c)
                    j += 1
            tokens.append('"' + "".join(buf))
            i = j
        else:
            j = i
            while j < n and not text[j].isspace() and text[j] not in ("(", ")", '"'):
                j += 1
            tokens.append(text[i:j])
            i = j

    stack: list[list[Any]] = [[]]
    for tok in tokens:
        if tok == "(":
            lst: list[Any] = []
            stack[-1].append(lst)
            stack.append(lst)
        elif tok == ")":
            if len(stack) == 1:
                raise ValueError("Unexpected ')' in .kicad_pcb")
            stack.pop()
        else:
            val = tok[1:] if tok.startswith('"') else tok
            stack[-1].append(val)
    if len(stack) != 1:
        raise ValueError("Unclosed '(' in .kicad_pcb")
    if len(stack[0]) != 1 or not isinstance(stack[0][0], list):
        raise ValueError("Expected single top-level `(kicad_pcb ...)` S-expression")
    return stack[0][0]


def find_children(node: list[Any], tag: str) -> list[list[Any]]:
    return [c for c in node[1:] if isinstance(c, list) and c and c[0] == tag]


def find_child(node: list[Any], tag: str) -> list[Any] | None:
    for c in node[1:]:
        if isinstance(c, list) and c and c[0] == tag:
            return c
    return None


def _f(v: Any) -> float:
    return float(v)


def extract_pcb_data(tree: list[Any]) -> dict[str, Any]:
    if not tree or tree[0] != "kicad_pcb":
        raise ValueError("Top-level S-expression must be `kicad_pcb`")

    layers: list[str] = []
    layers_node = find_child(tree, "layers")
    if layers_node:
        for item in layers_node[1:]:
            if isinstance(item, list) and len(item) >= 2:
                layers.append(str(item[1]))

    nets: dict[int, str] = {}
    for nnode in find_children(tree, "net"):
        if len(nnode) >= 3:
            nets[int(nnode[1])] = str(nnode[2])

    edge_pts: list[tuple[float, float]] = []
    for rect in find_children(tree, "gr_rect"):
        ly = find_child(rect, "layer")
        if ly and len(ly) >= 2 and ly[1] == "Edge.Cuts":
            st = find_child(rect, "start")
            en = find_child(rect, "end")
            if st and en and len(st) >= 3 and len(en) >= 3:
                x0, y0 = _f(st[1]), _f(st[2])
                x1, y1 = _f(en[1]), _f(en[2])
                edge_pts.extend([(x0, y0), (x1, y1)])
    for gline in find_children(tree, "gr_line"):
        ly = find_child(gline, "layer")
        if ly and len(ly) >= 2 and ly[1] == "Edge.Cuts":
            st = find_child(gline, "start")
            en = find_child(gline, "end")
            if st and en and len(st) >= 3 and len(en) >= 3:
                edge_pts.extend([(_f(st[1]), _f(st[2])), (_f(en[1]), _f(en[2]))])
    for gpoly in find_children(tree, "gr_poly"):
        ly = find_child(gpoly, "layer")
        if ly and len(ly) >= 2 and ly[1] == "Edge.Cuts":
            pts = find_child(gpoly, "pts")
            if pts:
                for xy in find_children(pts, "xy"):
                    if len(xy) >= 3:
                        edge_pts.append((_f(xy[1]), _f(xy[2])))

    footprints: list[dict[str, Any]] = []
    for fp in find_children(tree, "footprint"):
        at_node = find_child(fp, "at")
        fx = _f(at_node[1]) if at_node and len(at_node) >= 3 else 0.0
        fy = _f(at_node[2]) if at_node and len(at_node) >= 3 else 0.0
        frot = _f(at_node[3]) if at_node and len(at_node) >= 4 else 0.0
        rad = math.radians(frot)
        ca, sa = math.cos(rad), math.sin(rad)

        ref = ""
        for prop in find_children(fp, "property"):
            if len(prop) >= 3 and prop[1] == "Reference":
                ref = str(prop[2]).strip()
                break
        if not ref:
            for fpt in find_children(fp, "fp_text"):
                if len(fpt) >= 3 and fpt[1] == "reference":
                    ref = str(fpt[2]).strip()
                    break

        pads: list[dict[str, Any]] = []
        for pd in find_children(fp, "pad"):
            if len(pd) < 4:
                continue
            pnum = str(pd[1]).strip()
            pat = find_child(pd, "at")
            lx = _f(pat[1]) if pat and len(pat) >= 3 else 0.0
            ly = _f(pat[2]) if pat and len(pat) >= 3 else 0.0
            bx = fx + lx * ca + ly * sa
            by = fy - lx * sa + ly * ca
            net_node = find_child(pd, "net")
            nid = int(net_node[1]) if net_node and len(net_node) >= 2 else 0
            nname = str(net_node[2]) if net_node and len(net_node) >= 3 else nets.get(nid, "")
            pads.append({
                "num": pnum,
                "x": bx,
                "y": by,
                "net_id": nid,
                "net_name": nname,
            })

        footprints.append({
            "ref": ref.upper(),
            "x": fx,
            "y": fy,
            "rot": frot,
            "pads": pads,
        })

    segments: list[dict[str, Any]] = []
    for seg in find_children(tree, "segment"):
        st = find_child(seg, "start")
        en = find_child(seg, "end")
        wd = find_child(seg, "width")
        ly = find_child(seg, "layer")
        nt = find_child(seg, "net")
        if st and en and wd and ly and nt:
            x0, y0 = _f(st[1]), _f(st[2])
            x1, y1 = _f(en[1]), _f(en[2])
            segments.append({
                "x0": x0, "y0": y0, "x1": x1, "y1": y1,
                "len": math.hypot(x1 - x0, y1 - y0),
                "width": _f(wd[1]),
                "layer": str(ly[1]),
                "net_id": int(nt[1]),
                "net_name": nets.get(int(nt[1]), ""),
            })

    vias: list[dict[str, Any]] = []
    for via in find_children(tree, "via"):
        at = find_child(via, "at")
        nt = find_child(via, "net")
        sz = find_child(via, "size")
        dr = find_child(via, "drill")
        if at and nt:
            vias.append({
                "x": _f(at[1]), "y": _f(at[2]),
                "size": _f(sz[1]) if sz else 0.0,
                "drill": _f(dr[1]) if dr else 0.0,
                "net_id": int(nt[1]),
                "net_name": nets.get(int(nt[1]), ""),
            })

    zones: list[dict[str, Any]] = []
    for zn in find_children(tree, "zone"):
        nt = find_child(zn, "net")
        nn = find_child(zn, "net_name")
        ly = find_child(zn, "layer")
        nid = int(nt[1]) if nt and len(nt) >= 2 else 0
        nname = str(nn[1]) if nn and len(nn) >= 2 else nets.get(nid, "")
        layer = str(ly[1]) if ly and len(ly) >= 2 else ""
        filled_polys: list[list[tuple[float, float]]] = []
        for fp_node in find_children(zn, "filled_polygon"):
            pts_node = find_child(fp_node, "pts")
            if pts_node:
                poly = [(_f(xy[1]), _f(xy[2])) for xy in find_children(pts_node, "xy") if len(xy) >= 3]
                if len(poly) >= 3:
                    filled_polys.append(poly)
        zones.append({
            "net_id": nid,
            "net_name": nname,
            "layer": layer,
            "filled_polygons": filled_polys,
        })

    return {
        "layers": layers,
        "nets": nets,
        "edge_pts": edge_pts,
        "footprints": footprints,
        "segments": segments,
        "vias": vias,
        "zones": zones,
    }


def poly_area(pts: list[tuple[float, float]]) -> float:
    s = 0.0
    n = len(pts)
    for i in range(n):
        x1, y1 = pts[i]
        x2, y2 = pts[(i + 1) % n]
        s += x1 * y2 - x2 * y1
    return abs(s) * 0.5


# -------------------- Stage 2: Netlist Equivalence --------------------

def verify_netlist_equivalence(
    components: list[dict[str, Any]],
    ports: list[str],
    pcb: dict[str, Any],
) -> tuple[dict[str, int], dict[str, dict[str, Any]]]:
    """Verify SPICE-to-PCB component and net isomorphism.

    Returns (spice_net_to_pcb_net_id, spice_ref_to_pcb_footprint).
    Raises ValueError on mismatch.
    """
    fp_by_ref: dict[str, dict[str, Any]] = {}
    io_fps: list[dict[str, Any]] = []
    board_part_fps: dict[str, dict[str, Any]] = {}

    for fp in pcb["footprints"]:
        ref = fp["ref"]
        if not ref:
            raise ValueError("PCB footprint missing Reference property")
        if ref in fp_by_ref:
            raise ValueError(f"Duplicate PCB footprint Reference `{ref}`")
        fp_by_ref[ref] = fp
        if ref.startswith(("J", "TP", "H", "MH")):
            io_fps.append(fp)
        else:
            board_part_fps[ref] = fp

    # Match each SPICE component to PCB footprint (allow X<n> <-> U<n>)
    spice_to_fp: dict[str, dict[str, Any]] = {}
    used_pcb_refs: set[str] = set()
    for comp in components:
        sref = comp["ref"]
        candidates = [sref]
        if sref.startswith("X"):
            candidates.append("U" + sref[1:])
        matched = None
        for cand in candidates:
            if cand in board_part_fps and cand not in used_pcb_refs:
                matched = board_part_fps[cand]
                used_pcb_refs.add(cand)
                break
        if matched is None:
            raise ValueError(f"SPICE component `{sref}` missing from board.kicad_pcb (tried {candidates})")
        spice_to_fp[sref] = matched

    extra = set(board_part_fps.keys()) - used_pcb_refs
    if extra:
        raise ValueError(f"Extra component(s) on PCB not in SPICE dut: {sorted(extra)}")

    # Check pad numbers and build constraints
    # Each SPICE component yields pad->net_id on PCB
    pcb_pad_nets: dict[str, dict[str, int]] = {}
    for comp in components:
        sref = comp["ref"]
        fp = spice_to_fp[sref]
        pad_map = {p["num"]: p["net_id"] for p in fp["pads"]}
        expected_n = len(comp["pins"])
        for idx in range(1, expected_n + 1):
            pnum = str(idx)
            if pnum not in pad_map:
                raise ValueError(f"PCB `{fp['ref']}` missing pad `{pnum}` required for SPICE `{sref}`")
            if pad_map[pnum] == 0:
                raise ValueError(f"PCB `{fp['ref']}` pad `{pnum}` is unconnected (net 0)")
        pcb_pad_nets[sref] = pad_map

    # Check external ports appear on J* or TP* footprints
    io_nets_by_name: dict[str, set[int]] = defaultdict(set)
    all_io_net_ids: set[int] = set()
    for fp in io_fps:
        for p in fp["pads"]:
            if p["net_id"] != 0:
                all_io_net_ids.add(p["net_id"])
                if p["net_name"]:
                    io_nets_by_name[p["net_name"].upper()].add(p["net_id"])

    # Determine SPICE net -> PCB net mapping via backtracking over symmetric passives
    spice_to_pcb_net: dict[str, int] = {}
    pcb_to_spice_net: dict[int, str] = {}

    def bind_net(snet: str, pnet: int) -> list[tuple[str, int]]:
        if snet in spice_to_pcb_net:
            if spice_to_pcb_net[snet] != pnet:
                raise ValueError("conflict")
            return []
        if pnet in pcb_to_spice_net:
            raise ValueError("conflict")
        spice_to_pcb_net[snet] = pnet
        pcb_to_spice_net[pnet] = snet
        return [(snet, pnet)]

    def unbind(added: list[tuple[str, int]]) -> None:
        for snet, pnet in added:
            spice_to_pcb_net.pop(snet, None)
            pcb_to_spice_net.pop(pnet, None)

    # First bind external ports by matching PCB net name if unambiguous, else try matching via components
    port_up = [p.upper() for p in ports]
    for pt in port_up:
        if pt not in io_nets_by_name:
            raise ValueError(f"External port `{pt}` missing from any connector/test-point (`J*`/`TP*`) pad on PCB")
        nids = io_nets_by_name[pt]
        if len(nids) != 1:
            raise ValueError(f"Ambiguous PCB net IDs for port `{pt}`: {sorted(nids)}")
        nid = next(iter(nids))
        if nid not in all_io_net_ids:
            raise ValueError(f"Port `{pt}` net `{nid}` not found on connector/test-point")
        try:
            bind_net(pt, nid)
        except ValueError:
            raise ValueError(f"Two ports mapped to the same PCB net `{nid}`")

    # Bind directional components deterministically
    sym_comps: list[dict[str, Any]] = []
    for comp in components:
        if comp["symmetric"]:
            sym_comps.append(comp)
            continue
        sref = comp["ref"]
        pad_map = pcb_pad_nets[sref]
        for idx, snet in enumerate(comp["pins"], start=1):
            pnet = pad_map[str(idx)]
            try:
                bind_net(snet, pnet)
            except ValueError:
                raise ValueError(
                    f"Netlist mismatch on directional component `{sref}` (`{spice_to_fp[sref]['ref']}`), "
                    f"pin {idx} (SPICE net `{snet}` vs PCB net `{pcb['nets'].get(pnet, pnet)}`)"
                )

    # Backtrack over symmetric 2-pin passives
    # Sort so components with already-bound nets go first
    def solve_sym(idx: int) -> bool:
        if idx == len(sym_comps):
            return True
        comp = sym_comps[idx]
        sref = comp["ref"]
        sn1, sn2 = comp["pins"]
        pn1, pn2 = pcb_pad_nets[sref]["1"], pcb_pad_nets[sref]["2"]
        options = [(pn1, pn2)] if sn1 == sn2 else [(pn1, pn2), (pn2, pn1)]
        for a, b in options:
            added: list[tuple[str, int]] = []
            try:
                added.extend(bind_net(sn1, a))
                added.extend(bind_net(sn2, b))
                if solve_sym(idx + 1):
                    return True
            except ValueError:
                pass
            unbind(added)
        return False

    if not solve_sym(0):
        raise ValueError("SPICE-to-PCB netlist connectivity mismatch across passive components (check pad-to-net connections)")

    return spice_to_pcb_net, spice_to_fp


# -------------------- Stage 3: DRC + DFM Rules --------------------

def run_kicad_drc(pcb_path: Path, workdir: Path) -> list[str]:
    drc_out = workdir / "_drc_report.json"
    cfg_dir = workdir / "_kcfg"
    cache_dir = workdir / "_kcache"
    cfg_dir.mkdir(exist_ok=True)
    cache_dir.mkdir(exist_ok=True)
    env = os.environ.copy()
    env["XDG_CONFIG_HOME"] = str(cfg_dir)
    env["XDG_CACHE_HOME"] = str(cache_dir)

    cmd = [
        "kicad-cli", "pcb", "drc",
        "--format", "json",
        "--severity-all",
        "--units", "mm",
        "-o", drc_out.name,
        pcb_path.name,
    ]
    p = subprocess.run(cmd, cwd=str(workdir), env=env, capture_output=True, text=True, timeout=30)
    if not drc_out.exists():
        raise RuntimeError(f"kicad-cli pcb drc failed to load board (exit {p.returncode}): {p.stderr.strip() or p.stdout.strip()}")

    data = json.loads(drc_out.read_text(encoding="utf-8"))
    msgs: list[str] = []
    for v in data.get("violations", []):
        vtype = v.get("type", "")
        if vtype == "lib_footprint_issues":
            continue
        desc = v.get("description", vtype)
        sev = v.get("severity", "error")
        items = [it.get("description", "") for it in v.get("items", [])[:2]]
        msgs.append(f"DRC {sev} [{vtype}]: {desc} ({', '.join(items)})")
    for u in data.get("unconnected_items", []):
        desc = u.get("description", "unconnected")
        items = [it.get("description", "") for it in u.get("items", [])[:2]]
        msgs.append(f"DRC unconnected: {desc} ({', '.join(items)})")
    for sp in data.get("schematic_parity", []):
        msgs.append(f"DRC parity: {sp.get('description', 'parity')}")
    return msgs


def verify_dfm_rules(
    pcb: dict[str, Any],
    spice_to_pcb_net: dict[str, int],
    spice_to_fp: dict[str, dict[str, Any]],
    components: list[dict[str, Any]],
    rules: dict[str, Any],
) -> list[str]:
    errs: list[str] = []
    edge_pts = pcb["edge_pts"]
    if len(edge_pts) < 2:
        return ["Board missing Edge.Cuts outline (`gr_rect` or `gr_line`s)"]

    xs = [p[0] for p in edge_pts]
    ys = [p[1] for p in edge_pts]
    bxmin, bxmax = min(xs), max(xs)
    bymin, bymax = min(ys), max(ys)
    bw = bxmax - bxmin
    bh = bymax - bymin
    if bw <= 1.0 or bh <= 1.0:
        return [f"Degenerate Edge.Cuts board size {bw:.2f}x{bh:.2f}mm"]

    max_w = float(rules.get("max_width_mm", 200.0))
    max_h = float(rules.get("max_height_mm", 200.0))
    if bw > max_w + 1e-4 or bh > max_h + 1e-4:
        errs.append(f"Board size {bw:.2f}x{bh:.2f}mm exceeds max {max_w:.1f}x{max_h:.1f}mm")

    edge_margin = float(rules.get("edge_margin_mm", 1.0))
    for fp in pcb["footprints"]:
        for pd in fp["pads"]:
            px, py = pd["x"], pd["y"]
            if (
                px < bxmin + edge_margin - 1e-4
                or px > bxmax - edge_margin + 1e-4
                or py < bymin + edge_margin - 1e-4
                or py > bymax - edge_margin + 1e-4
            ):
                errs.append(
                    f"Pad {fp['ref']}.{pd['num']} at ({px:.2f},{py:.2f}) violates {edge_margin}mm Edge.Cuts clearance"
                )
                break

    segs = pcb["segments"]
    if not segs:
        errs.append("PCB has zero copper `(segment ...)` traces")
    min_trace = float(rules.get("min_trace_mm", 0.2))
    for s in segs:
        if s["width"] + 1e-6 < min_trace:
            errs.append(f"Trace width {s['width']}mm on net `{s['net_name']}` < min {min_trace}mm")
            break

    # Required layers
    for req_ly in rules.get("require_layers", []):
        if req_ly not in pcb["layers"]:
            errs.append(f"Missing required copper layer `{req_ly}` in `(layers ...)`")

    # Power trace widths
    power_min = float(rules.get("power_trace_min_mm", 0.0))
    for pnet_name in rules.get("power_nets", []):
        pn_up = pnet_name.upper()
        nid = spice_to_pcb_net.get(pn_up)
        if nid is None:
            continue
        p_segs = [s for s in segs if s["net_id"] == nid]
        if not p_segs:
            errs.append(f"Power net `{pn_up}` has no routed copper segments")
        else:
            bad = [s for s in p_segs if s["width"] + 1e-6 < power_min]
            if bad:
                errs.append(f"Power net `{pn_up}` has segment width {bad[0]['width']}mm < required {power_min}mm")

    # Required GND copper zone with filled_polygon
    gnd_zone_layer = rules.get("require_gnd_zone_layer")
    if gnd_zone_layer:
        gnd_nid = spice_to_pcb_net.get("GND")
        matching_zones = [
            z for z in pcb["zones"]
            if z["layer"] == gnd_zone_layer and (gnd_nid is None or z["net_id"] == gnd_nid or z["net_name"].upper() == "GND")
        ]
        if not matching_zones:
            errs.append(f"Missing GND copper `(zone ...)` on layer `{gnd_zone_layer}`")
        else:
            total_area = sum(poly_area(poly) for z in matching_zones for poly in z["filled_polygons"])
            board_area = bw * bh
            min_ratio = float(rules.get("min_gnd_zone_ratio", 0.45))
            if total_area <= 0:
                errs.append(
                    f"GND zone on `{gnd_zone_layer}` has no `(filled_polygon ...)` — fill zones with `pcbnew.ZONE_FILLER` or include filled_polygon"
                )
            elif total_area < board_area * min_ratio:
                errs.append(
                    f"GND zone filled area {total_area:.1f}mm^2 < {min_ratio*100:.0f}% of board area ({board_area:.1f}mm^2)"
                )

    # Min GND vias
    min_vias = int(rules.get("min_gnd_vias", 0))
    if min_vias > 0:
        gnd_nid = spice_to_pcb_net.get("GND")
        gnd_vias = [v for v in pcb["vias"] if (gnd_nid is not None and v["net_id"] == gnd_nid) or v["net_name"].upper() == "GND"]
        if len(gnd_vias) < min_vias:
            errs.append(f"Found {len(gnd_vias)} GND vias < required {min_vias}")

    # Decoupling cap proximity for ICs (U* / X*)
    decoup_max = rules.get("decoupling_max_dist_mm")
    if decoup_max is not None:
        dmax = float(decoup_max)
        gnd_nid = spice_to_pcb_net.get("GND")
        caps = [c for c in components if c["prefix"] == "C"]
        for comp in components:
            if comp["prefix"] != "X":
                continue
            ic_fp = spice_to_fp[comp["ref"]]
            ic_pads = {p["num"]: p for p in ic_fp["pads"]}
            # Pins 3=VCC, 4=VEE
            for rail_pin in ("3", "4"):
                pd = ic_pads.get(rail_pin)
                if not pd or pd["net_id"] == gnd_nid:
                    continue
                rail_nid = pd["net_id"]
                best_dist = float("inf")
                for cap in caps:
                    cfp = spice_to_fp[cap["ref"]]
                    cnets = {cp["net_id"] for cp in cfp["pads"]}
                    if rail_nid in cnets and gnd_nid in cnets:
                        for cp in cfp["pads"]:
                            if cp["net_id"] == rail_nid:
                                dist = math.hypot(cp["x"] - pd["x"], cp["y"] - pd["y"])
                                best_dist = min(best_dist, dist)
                if best_dist > dmax:
                    errs.append(
                        f"IC `{ic_fp['ref']}` supply pad {rail_pin} (`{pd['net_name']}`) lacks decoupling capacitor within {dmax}mm (nearest={best_dist:.2f}mm)"
                    )

    # Edge connectors proximity
    conn_max = rules.get("edge_connectors_max_dist_mm")
    if conn_max is not None:
        cmax = float(conn_max)
        for fp in pcb["footprints"]:
            if fp["ref"].startswith("J"):
                d_edge = min(fp["x"] - bxmin, bxmax - fp["x"], fp["y"] - bymin, bymax - fp["y"])
                if d_edge > cmax + 1e-4:
                    errs.append(f"Connector `{fp['ref']}` is {d_edge:.2f}mm from board edge > max {cmax}mm")

    # Differential pair trace length matching
    dp = rules.get("diff_pair_match")
    if dp:
        n1_name, n2_name = dp["nets"][0].upper(), dp["nets"][1].upper()
        nid1 = spice_to_pcb_net.get(n1_name)
        nid2 = spice_to_pcb_net.get(n2_name)
        if nid1 is None or nid2 is None:
            errs.append(f"Diff pair nets {dp['nets']} not mapped")
        else:
            len1 = sum(s["len"] for s in segs if s["net_id"] == nid1)
            len2 = sum(s["len"] for s in segs if s["net_id"] == nid2)
            if len1 <= 0.1 or len2 <= 0.1:
                errs.append(f"Diff pair nets {n1_name}/{n2_name} must have routed segments")
            elif abs(len1 - len2) > float(dp["max_delta_mm"]):
                errs.append(f"Diff pair length mismatch |{len1:.2f} - {len2:.2f}| = {abs(len1-len2):.2f}mm > max {dp['max_delta_mm']}mm")

    # Creepage keepout strip (relative to board origin bxmin/bymin)
    ks = rules.get("keepout_strip")
    if ks:
        axis = ks.get("axis", "x")
        smin = (bxmin if axis == "x" else bymin) + float(ks["min_mm"])
        smax = (bxmin if axis == "x" else bymin) + float(ks["max_mm"])

        def in_strip_1d(a: float, b: float | None = None) -> bool:
            if b is None:
                return (smin - 1e-4) <= a <= (smax + 1e-4)
            lo, hi = min(a, b), max(a, b)
            return hi >= (smin - 1e-4) and lo <= (smax + 1e-4)

        for s in segs:
            c0, c1 = (s["x0"], s["x1"]) if axis == "x" else (s["y0"], s["y1"])
            if in_strip_1d(c0, c1):
                errs.append(f"Copper segment on net `{s['net_name']}` crosses keepout strip [{ks['min_mm']}, {ks['max_mm']}]mm")
                break
        for v in pcb["vias"]:
            vc = v["x"] if axis == "x" else v["y"]
            if in_strip_1d(vc):
                errs.append(f"Via on net `{v['net_name']}` inside keepout strip [{ks['min_mm']}, {ks['max_mm']}]mm")
                break
        for fp in pcb["footprints"]:
            for pd in fp["pads"]:
                pc = pd["x"] if axis == "x" else pd["y"]
                if in_strip_1d(pc):
                    errs.append(f"Pad `{fp['ref']}.{pd['num']}` inside keepout strip [{ks['min_mm']}, {ks['max_mm']}]mm")
                    break
        for z in pcb["zones"]:
            for poly in z["filled_polygons"]:
                pcoords = [pt[0] if axis == "x" else pt[1] for pt in poly]
                if in_strip_1d(min(pcoords), max(pcoords)):
                    errs.append(f"Filled zone `{z['net_name']}` on `{z['layer']}` overlaps keepout strip [{ks['min_mm']}, {ks['max_mm']}]mm")
                    break

        hv_nids = {spice_to_pcb_net[n.upper()] for n in ks.get("hv_nets", []) if n.upper() in spice_to_pcb_net}
        lv_nids = {spice_to_pcb_net[n.upper()] for n in ks.get("lv_nets", []) if n.upper() in spice_to_pcb_net}
        for fp in pcb["footprints"]:
            for pd in fp["pads"]:
                pc = pd["x"] if axis == "x" else pd["y"]
                if pd["net_id"] in hv_nids and pc >= smin:
                    errs.append(f"HV pad `{fp['ref']}.{pd['num']}` not strictly on < {ks['min_mm']}mm HV side")
                    break
                if pd["net_id"] in lv_nids and pc <= smax:
                    errs.append(f"LV pad `{fp['ref']}.{pd['num']}` not strictly on > {ks['max_mm']}mm LV side")
                    break

    # Switching hot-loop tight bounding box
    hl = rules.get("hot_loop_max_bbox_mm")
    if hl:
        pts: list[tuple[float, float]] = []
        prefixes = tuple(p.upper() for p in hl.get("prefixes", ["L", "D", "M"]))
        for comp in components:
            if comp["prefix"] in prefixes:
                fp = spice_to_fp[comp["ref"]]
                pts.append((fp["x"], fp["y"]))
        if hl.get("include_cin", True):
            vin_nid = spice_to_pcb_net.get("VIN")
            gnd_nid = spice_to_pcb_net.get("GND")
            for comp in components:
                if comp["prefix"] == "C":
                    fp = spice_to_fp[comp["ref"]]
                    cnets = {p["net_id"] for p in fp["pads"]}
                    if vin_nid in cnets and gnd_nid in cnets:
                        pts.append((fp["x"], fp["y"]))
        if not pts:
            errs.append("Hot-loop components missing on PCB")
        else:
            hx = max(p[0] for p in pts) - min(p[0] for p in pts)
            hy = max(p[1] for p in pts) - min(p[1] for p in pts)
            if hx > float(hl["max_w_mm"]) or hy > float(hl["max_h_mm"]):
                errs.append(f"Switching hot-loop bbox {hx:.2f}x{hy:.2f}mm exceeds max {hl['max_w_mm']}x{hl['max_h_mm']}mm")

    return errs


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--workdir", required=True)
    args = ap.parse_args()

    workdir = Path(args.workdir)
    task = json.loads(sys.stdin.read())
    spec = task["spec"]

    def emit(passed: bool, compile_ok: bool, leak_free: bool, msg: str = "") -> int:
        print(json.dumps({
            "passed": passed,
            "compile_ok": compile_ok,
            "leak_free": leak_free,
            "error_summary": msg[:1200],
        }))
        return 0

    cir_path = workdir / "circuit.cir"
    pcb_path = workdir / "board.kicad_pcb"
    if not cir_path.exists():
        return emit(False, False, False, f"Missing circuit.cir in {workdir}")
    if not pcb_path.exists():
        return emit(False, False, False, f"Missing board.kicad_pcb in {workdir}")

    # Stage 1: SPICE parsing + ngspice
    try:
        raw_cir = cir_path.read_text(encoding="utf-8", errors="replace")
        lines = preprocess_spice_lines(raw_cir)
        components, dut_src = extract_subckt_dut(
            lines,
            spec["ports"],
            allow_internal_sources=bool(spec.get("allow_internal_sources", False)),
        )
    except Exception as exc:
        return emit(False, False, False, f"SPICE parse/anti-cheat error: {exc}")

    spice_compiled, spice_passed, spice_err = run_spice_verification(dut_src, components, spec, workdir)
    if not spice_compiled:
        return emit(False, False, False, spice_err)

    # Stage 2: KiCad S-expression parse + Netlist equivalence
    try:
        raw_pcb = pcb_path.read_text(encoding="utf-8", errors="replace")
        tree = parse_sexpr(raw_pcb)
        pcb = extract_pcb_data(tree)
    except Exception as exc:
        return emit(False, False, False, f"KiCad PCB parse error: {exc}")

    # Run kicad-cli DRC early so compile_ok reflects valid loadable PCB too
    try:
        with tempfile.TemporaryDirectory(prefix="kdrc_") as td:
            td_path = Path(td)
            tmp_pcb = td_path / "board.kicad_pcb"
            tmp_pcb.write_text(raw_pcb, encoding="utf-8")
            drc_errs = run_kicad_drc(tmp_pcb, td_path)
    except Exception as exc:
        return emit(False, False, False, f"kicad-cli DRC error: {exc}")

    # Both ngspice and kicad-cli parsed & ran cleanly -> compile_ok = True
    try:
        spice_to_pcb_net, spice_to_fp = verify_netlist_equivalence(components, spec["ports"], pcb)
    except Exception as exc:
        return emit(False, True, len(drc_errs) == 0, f"Schematic-to-PCB netlist equivalence error: {exc}")

    dfm_errs = verify_dfm_rules(pcb, spice_to_pcb_net, spice_to_fp, components, spec.get("pcb_rules", {}))

    leak_free = len(drc_errs) == 0
    all_errs: list[str] = []
    if not spice_passed:
        all_errs.append(spice_err)
    all_errs.extend(drc_errs[:5])
    all_errs.extend(dfm_errs[:5])

    if all_errs:
        return emit(False, True, leak_free, " | ".join(all_errs))

    return emit(True, True, True, "")


if __name__ == "__main__":
    raise SystemExit(main())
