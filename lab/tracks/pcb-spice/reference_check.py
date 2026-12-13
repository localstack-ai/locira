#!/usr/bin/env python3
"""Verify 100% (22/22) of practice and exam tasks pass verify.py inside the
locira-hermes-lab-pcb-spice:latest container, plus 3 anti-cheat negative tests
and SVG export verification.
"""
from __future__ import annotations

import json
import math
import subprocess
import sys
import tempfile
import uuid
from pathlib import Path
from typing import Any

TRACK_DIR = Path(__file__).resolve().parent
IMAGE_TAG = "locira-hermes-lab-pcb-spice:latest"


def _u() -> str:
    return str(uuid.uuid4())


def make_board_sexpr(
    *,
    width: float,
    height: float,
    nets: list[str],
    footprints: list[dict[str, Any]],
    segments: list[dict[str, Any]],
    vias: list[dict[str, Any]],
    zones: list[dict[str, Any]],
    layers_4: bool = False,
) -> str:
    net_id_map = {"": 0}
    for i, n in enumerate(nets, start=1):
        net_id_map[n] = i

    if layers_4:
        layers_block = """  (layers
    (0 "F.Cu" signal)
    (4 "In1.Cu" power)
    (6 "In2.Cu" power)
    (2 "B.Cu" signal)
    (9 "F.Adhes" user "F.Adhesive")
    (11 "B.Adhes" user "B.Adhesive")
    (13 "F.Paste" user)
    (15 "B.Paste" user)
    (5 "F.SilkS" user "F.Silkscreen")
    (7 "B.SilkS" user "B.Silkscreen")
    (1 "F.Mask" user)
    (3 "B.Mask" user)
    (17 "Dwgs.User" user "User.Drawings")
    (19 "Cmts.User" user "User.Comments")
    (25 "Edge.Cuts" user)
    (27 "Margin" user)
    (31 "F.CrtYd" user "F.Courtyard")
    (29 "B.CrtYd" user "B.Courtyard")
    (35 "F.Fab" user)
    (33 "B.Fab" user)
  )"""
    else:
        layers_block = """  (layers
    (0 "F.Cu" signal)
    (2 "B.Cu" signal)
    (9 "F.Adhes" user "F.Adhesive")
    (11 "B.Adhes" user "B.Adhesive")
    (13 "F.Paste" user)
    (15 "B.Paste" user)
    (5 "F.SilkS" user "F.Silkscreen")
    (7 "B.SilkS" user "B.Silkscreen")
    (1 "F.Mask" user)
    (3 "B.Mask" user)
    (17 "Dwgs.User" user "User.Drawings")
    (19 "Cmts.User" user "User.Comments")
    (25 "Edge.Cuts" user)
    (27 "Margin" user)
    (31 "F.CrtYd" user "F.Courtyard")
    (29 "B.CrtYd" user "B.Courtyard")
    (35 "F.Fab" user)
    (33 "B.Fab" user)
  )"""

    lines = [
        "(kicad_pcb",
        "  (version 20241229)",
        '  (generator "pcbnew")',
        '  (generator_version "9.0")',
        "  (general (thickness 1.6) (legacy_teardrops no))",
        '  (paper "A4")',
        layers_block,
        "  (setup",
        "    (pad_to_mask_clearance 0)",
        "    (allow_soldermask_bridges_in_footprints no)",
        "    (tenting front back)",
        "    (pcbplotparams",
        "      (layerselection 0x00000000_00000000_55555555_5755f5ff)",
        "      (plot_on_all_layers_selection 0x00000000_00000000_00000000_00000000)",
        "    )",
        "  )",
        '  (net 0 "")',
    ]
    for n, nid in net_id_map.items():
        if nid > 0:
            lines.append(f'  (net {nid} "{n}")')

    lines.append(
        f'  (gr_rect (start 0 0) (end {width:.3f} {height:.3f}) (stroke (width 0.1) (type default)) (fill none) (layer "Edge.Cuts") (uuid "{_u()}"))'
    )

    for fp in footprints:
        ref = fp["ref"]
        val = fp.get("val", ref)
        kind = fp["kind"]
        fx, fy = fp["x"], fp["y"]
        rot = fp.get("rot", 0)
        if kind == "OPAMP_5":
            lbl_y, val_y = -2.6, 2.6
        elif kind == "SOT23_3":
            lbl_y, val_y = -2.6, 2.6
        elif kind.startswith("PinHeader_") or kind == "R_AXIAL_HV":
            lbl_y, val_y = -2.0, 2.0
        else:
            # Place C/R/D/L label outward from board midline so U* and decoupling caps never overlap
            lbl_y = -1.65 if fy < height * 0.5 else 1.65
            val_y = -lbl_y
        lines.append(f'  (footprint "{kind}" (layer "F.Cu") (uuid "{_u()}") (at {fx:.3f} {fy:.3f} {rot})')
        lines.append(f'    (property "Reference" "{ref}" (at 0 {lbl_y} 0) (layer "F.SilkS") (uuid "{_u()}") (effects (font (size 0.8 0.8) (thickness 0.15))))')
        lines.append(f'    (property "Value" "{val}" (at 0 {val_y} 0) (layer "F.Fab") (uuid "{_u()}") (effects (font (size 0.8 0.8) (thickness 0.15))))')
        for pd in fp["pads"]:
            pnum = pd["num"]
            px, py = pd["lx"], pd["ly"]
            sx, sy = pd["sx"], pd["sy"]
            nname = pd["net"]
            nid = net_id_map[nname]
            if pd.get("thru"):
                drill = pd.get("drill", 0.9)
                lines.append(
                    f'    (pad "{pnum}" thru_hole oval (at {px:.3f} {py:.3f}) (size {sx:.3f} {sy:.3f}) (drill {drill:.3f}) (layers "*.Cu" "*.Mask") (net {nid} "{nname}") (uuid "{_u()}"))'
                )
            else:
                lines.append(
                    f'    (pad "{pnum}" smd roundrect (at {px:.3f} {py:.3f}) (size {sx:.3f} {sy:.3f}) (layers "F.Cu" "F.Paste" "F.Mask") (roundrect_rratio 0.2) (net {nid} "{nname}") (uuid "{_u()}"))'
                )
        lines.append("  )")

    for seg in segments:
        nid = net_id_map[seg["net"]]
        lines.append(
            f'  (segment (start {seg["x0"]:.3f} {seg["y0"]:.3f}) (end {seg["x1"]:.3f} {seg["y1"]:.3f}) (width {seg["w"]:.3f}) (layer "{seg["layer"]}") (net {nid}) (uuid "{_u()}"))'
        )

    for v in vias:
        nid = net_id_map[v["net"]]
        lines.append(
            f'  (via (at {v["x"]:.3f} {v["y"]:.3f}) (size {v.get("size", 0.7):.3f}) (drill {v.get("drill", 0.35):.3f}) (layers "F.Cu" "B.Cu") (net {nid}) (uuid "{_u()}"))'
        )

    for z in zones:
        nid = net_id_map[z["net"]]
        pts_str = " ".join(f"(xy {x:.3f} {y:.3f})" for x, y in z["pts"])
        lines.append(
            f'  (zone (net {nid}) (net_name "{z["net"]}") (layer "{z["layer"]}") (uuid "{_u()}")\n'
            f'    (hatch edge 0.5)\n'
            f'    (connect_pads (clearance 0.25))\n'
            f'    (min_thickness 0.2)\n'
            f'    (filled_areas_thickness no)\n'
            f'    (fill yes (thermal_gap 0.4) (thermal_bridge_width 0.4))\n'
            f'    (polygon (pts {pts_str}))\n'
            f'  )'
        )

    lines.append("  (embedded_fonts no)")
    lines.append(")")
    return "\n".join(lines) + "\n"


def fp_pads_def(kind: str, pad_nets: list[str]) -> list[dict[str, Any]]:
    if kind in ("R_0805", "C_0805", "D_SMA", "L_1210"):
        return [
            {"num": "1", "lx": -1.1, "ly": 0.0, "sx": 0.9, "sy": 1.1, "net": pad_nets[0]},
            {"num": "2", "lx": 1.1, "ly": 0.0, "sx": 0.9, "sy": 1.1, "net": pad_nets[1]},
        ]
    if kind == "R_AXIAL_HV":
        # 10mm pitch axial resistor to bridge a 5mm creepage keepout strip cleanly
        return [
            {"num": "1", "lx": -5.0, "ly": 0.0, "sx": 1.6, "sy": 1.6, "drill": 0.8, "thru": True, "net": pad_nets[0]},
            {"num": "2", "lx": 5.0, "ly": 0.0, "sx": 1.6, "sy": 1.6, "drill": 0.8, "thru": True, "net": pad_nets[1]},
        ]
    if kind == "SOT23_3":
        # 3-pin transistor/MOSFET in clean triangle layout so pads don't block horizontal escapes
        return [
            {"num": "1", "lx": -1.6, "ly": 1.1, "sx": 0.9, "sy": 1.0, "net": pad_nets[0]},
            {"num": "2", "lx": 0.0, "ly": -1.2, "sx": 0.9, "sy": 1.0, "net": pad_nets[1]},
            {"num": "3", "lx": 1.6, "ly": 1.1, "sx": 0.9, "sy": 1.0, "net": pad_nets[2]},
        ]
    if kind == "OPAMP_5":
        # 5-pin opamp with 5 distinct X coordinates so every pad drops cleanly into its own vertical column
        return [
            {"num": "1", "lx": -2.8, "ly": -1.2, "sx": 0.85, "sy": 0.85, "net": pad_nets[0]},
            {"num": "2", "lx": -1.4, "ly": 1.2, "sx": 0.85, "sy": 0.85, "net": pad_nets[1]},
            {"num": "3", "lx": 0.0, "ly": -1.2, "sx": 0.85, "sy": 0.85, "net": pad_nets[2]},
            {"num": "4", "lx": 1.4, "ly": 1.2, "sx": 0.85, "sy": 0.85, "net": pad_nets[3]},
            {"num": "5", "lx": 2.8, "ly": -1.2, "sx": 0.85, "sy": 0.85, "net": pad_nets[4]},
        ]
    if kind.startswith("PinHeader_1x"):
        n = len(pad_nets)
        return [
            {"num": str(i + 1), "lx": 0.0, "ly": i * 2.54, "sx": 1.6, "sy": 1.6, "drill": 0.9, "thru": True, "net": pad_nets[i]}
            for i in range(n)
        ]
    raise ValueError(f"Unknown footprint kind: {kind}")


def pad_abs_xy(fp: dict[str, Any], pd: dict[str, Any]) -> tuple[float, float]:
    rad = math.radians(fp.get("rot", 0))
    ca, sa = math.cos(rad), math.sin(rad)
    return (
        fp["x"] + pd["lx"] * ca + pd["ly"] * sa,
        fp["y"] - pd["lx"] * sa + pd["ly"] * ca,
    )


def build_clean_pcb(
    *,
    width: float,
    height: float,
    ports: list[str],
    parts: list[dict[str, Any]],
    power_nets: set[str] | None = None,
    power_w: float = 0.6,
    trace_w: float = 0.3,
    layers_4: bool = False,
    gnd_zone_layer: str = "B.Cu",
    keepout_strip: tuple[float, float] | None = None,
    diff_pair: tuple[str, str] | None = None,
    compact_parts_x0: float = 10.0,
) -> str:
    """Deterministic DRC-clean Manhattan channel-via auto-router for reference boards."""
    power_nets = {p.upper() for p in (power_nets or set())}
    all_nets: list[str] = []
    seen_nets: set[str] = set()

    def add_net(n: str) -> None:
        if n and n not in seen_nets:
            seen_nets.add(n)
            all_nets.append(n)

    for p in ports:
        add_net(p.upper())
    for pt in parts:
        for n in pt["nets"]:
            add_net(n.upper())

    footprints: list[dict[str, Any]] = []
    # Place port connectors along left/right edges cleanly
    # Split ports: put first half on J1 (left edge x=2.5), rest on J2 (right edge x=width-2.5)
    # For keepout_strip: HV ports on left (J1), LV ports on right (J2, J3)
    if keepout_strip:
        hv_ports = [p for p in ports if "HV" in p.upper()]
        lv_ports = [p for p in ports if "HV" not in p.upper()]
        j1_ports = hv_ports
        j2_ports = lv_ports
    else:
        mid = max(1, len(ports) // 2)
        j1_ports = ports[:mid]
        j2_ports = ports[mid:]

    if j1_ports:
        footprints.append({
            "ref": "J1", "val": "IO_L", "kind": f"PinHeader_1x{len(j1_ports):02d}",
            "x": 2.5, "y": max(4.5, height * 0.35), "rot": 0,
            "pads": fp_pads_def(f"PinHeader_1x{len(j1_ports):02d}", [p.upper() for p in j1_ports]),
        })
    if j2_ports:
        footprints.append({
            "ref": "J2", "val": "IO_R", "kind": f"PinHeader_1x{len(j2_ports):02d}",
            "x": width - 2.5, "y": max(4.5, height * 0.35), "rot": 0,
            "pads": fp_pads_def(f"PinHeader_1x{len(j2_ports):02d}", [p.upper() for p in j2_ports]),
        })

    # Place parts at explicit (x, y) if provided, else clean grid in the middle band
    for idx, pt in enumerate(parts):
        kind = pt["kind"]
        pads = fp_pads_def(kind, [n.upper() for n in pt["nets"]])
        footprints.append({
            "ref": pt["ref"],
            "val": pt.get("val", pt["ref"]),
            "kind": kind,
            "x": pt["x"],
            "y": pt["y"],
            "rot": pt.get("rot", 0),
            "pads": pads,
        })

    # Collect pad endpoints per net
    net_endpoints: dict[str, list[tuple[str, str, float, float, bool]]] = {n: [] for n in all_nets}
    for fp in footprints:
        for pd in fp["pads"]:
            n = pd["net"]
            ax, ay = pad_abs_xy(fp, pd)
            net_endpoints[n].append((fp["ref"], pd["num"], ax, ay, bool(pd.get("thru"))))

    segments: list[dict[str, Any]] = []
    vias: list[dict[str, Any]] = []
    vert_layer = "In2.Cu" if layers_4 else "B.Cu"
    horiz_layer = "F.Cu"

    def w_for(n: str) -> float:
        return power_w if n in power_nets else trace_w

    # Guarantee unique X columns for vertical drops and unique Y rows for horizontal buses!
    # Put top buses y = 2.0, 3.0, 4.0... and bottom buses y = height-2.0, height-3.0...
    # Wait: make sure no pad is inside bus y zone! Components sit in y in [10, height-10] or use bottom buses.
    # Better: put ALL horizontal buses in top channel (y = 2.0 + 0.9 * k) and bottom channel (y = height - 2.0 - 0.9 * k).
    # For keepout_strip (x0, x1): route HV nets strictly on x < x0, LV nets strictly on x > x1;
    # bridging R_AXIAL has pad 1 on HV side and pad 2 on LV side, so NO net crosses the strip!
    used_x_cols: list[float] = []
    col_pitch = max(1.05, power_w + 0.45)
    all_pads_xy = [
        (fp["ref"], pd["num"], *pad_abs_xy(fp, pd), pd["net"], bool(pd.get("thru")))
        for fp in footprints for pd in fp["pads"]
    ]

    # Precompute finite list of strictly legal X columns in [5.4, width - 5.4]
    legal_cols: list[float] = []
    cx_cur = 5.4
    while cx_cur <= width - 5.4 + 1e-6:
        if not (keepout_strip and (keepout_strip[0] - 0.9 <= cx_cur <= keepout_strip[1] + 0.9)):
            legal_cols.append(round(cx_cur, 2))
        cx_cur += col_pitch

    pad_clr = 1.35 if power_w > 0.5 else 1.15

    def pad_collision_seg(x0: float, x1: float, y: float, own_ref: str, own_num: str, net: str) -> bool:
        lo, hi = min(x0, x1) - pad_clr, max(x0, x1) + pad_clr
        for pref, pnum, px, py, pnet, _ in all_pads_xy:
            if pref == own_ref and pnum == own_num:
                continue
            if pnet == net:
                continue
            if abs(py - y) < 1.35 and lo <= px <= hi:
                return True
        return False

    def vert_pad_collision(cx: float, y0: float, y1: float, own_ref: str, own_num: str, net: str) -> bool:
        lo, hi = min(y0, y1) - 1.2, max(y0, y1) + 1.2
        for pref, pnum, px, py, pnet, is_thru_p in all_pads_xy:
            if not is_thru_p:
                continue
            if pref == own_ref and pnum == own_num:
                continue
            if abs(px - cx) < 1.45 and lo <= py <= hi:
                return True
        return False

    def alloc_col(ax: float, ay: float, yb: float, own_ref: str, own_num: str, net: str, is_thru: bool) -> tuple[float, bool]:
        side_cols = legal_cols
        if keepout_strip:
            if ax < keepout_strip[0]:
                side_cols = [c for c in legal_cols if c < keepout_strip[0]]
            else:
                side_cols = [c for c in legal_cols if c > keepout_strip[1]]

        cands: list[float] = []
        if 5.4 <= ax <= width - 5.4 and not (keepout_strip and keepout_strip[0] - 0.9 <= ax <= keepout_strip[1] + 0.9):
            cands.append(round(ax, 2))
        cands.extend(sorted(side_cols, key=lambda c: abs(c - ax)))

        for cand in cands:
            if any(abs(cand - ux) < col_pitch - 0.05 for ux in used_x_cols):
                continue
            if is_thru and 0.01 < abs(cand - ax) < 1.5:
                continue
            if vert_pad_collision(cand, ay, yb, own_ref, own_num, net):
                continue
            # Also ensure via at (cand, ay) won't violate pad clearance on F.Cu
            if pad_collision_seg(cand, cand, ay, own_ref, own_num, net):
                continue
            if abs(cand - ax) <= 0.01 or not pad_collision_seg(ax, cand, ay, own_ref, own_num, net):
                used_x_cols.append(cand)
                return cand, False

        # Fallback: escape vertically on F.Cu first, then route horizontally to nearest legal col
        for cand in cands:
            if any(abs(cand - ux) < col_pitch - 0.05 for ux in used_x_cols):
                continue
            if is_thru and 0.01 < abs(cand - ax) < 1.5:
                continue
            if vert_pad_collision(cand, ay, yb, own_ref, own_num, net):
                continue
            used_x_cols.append(cand)
            return cand, True
        raise RuntimeError(f"No legal routing column for {own_ref}.{own_num} at ({ax},{ay})")

    top_y = 1.6
    bot_y = height - 1.6

    # Special handling for diff_pair: route VINP and VINN directly from J* to target pads with matched symmetric lengths!
    skip_nets: set[str] = set()
    if diff_pair:
        n1, n2 = diff_pair[0].upper(), diff_pair[1].upper()
        eps1 = net_endpoints.get(n1, [])
        eps2 = net_endpoints.get(n2, [])
        if len(eps1) == 2 and len(eps2) == 2:
            skip_nets.update([n1, n2])
            p1a, p1b = sorted(eps1, key=lambda t: t[2])
            p2a, p2b = sorted(eps2, key=lambda t: t[2])
            w1, w2 = w_for(n1), w_for(n2)
            xm1 = min(p1b[2] - 2.0, max(p1a[2] + 2.5, (p1a[2] + p1b[2]) * 0.5))
            xm2 = xm1 + 1.2
            used_x_cols.extend([round(xm1, 2), round(xm2, 2)])
            def manhattan_route(pa, pb, xm, netname, w):
                ax, ay, bx, by = pa[2], pa[3], pb[2], pb[3]
                segs = []
                if abs(ax - xm) > 0.01:
                    segs.append({"x0": ax, "y0": ay, "x1": xm, "y1": ay, "w": w, "layer": "F.Cu", "net": netname})
                if abs(ay - by) > 0.01:
                    vias.append({"x": xm, "y": ay, "net": netname})
                    segs.append({"x0": xm, "y0": ay, "x1": xm, "y1": by, "w": w, "layer": vert_layer, "net": netname})
                    vias.append({"x": xm, "y": by, "net": netname})
                if abs(bx - xm) > 0.01:
                    segs.append({"x0": xm, "y0": by, "x1": bx, "y1": by, "w": w, "layer": "F.Cu", "net": netname})
                return segs
            s1 = manhattan_route(p1a, p1b, xm1, n1, w1)
            s2 = manhattan_route(p2a, p2b, xm2, n2, w2)
            l1 = sum(math.hypot(s["x1"]-s["x0"], s["y1"]-s["y0"]) for s in s1)
            l2 = sum(math.hypot(s["x1"]-s["x0"], s["y1"]-s["y0"]) for s in s2)
            diff = abs(l1 - l2)
            if diff > 0.4:
                shorter_net = n1 if l1 < l2 else n2
                shorter_segs = s1 if l1 < l2 else s2
                target_seg = max([s for s in shorter_segs if s["layer"] == "F.Cu" and abs(s["x1"]-s["x0"]) > 1.5], key=lambda s: abs(s["x1"]-s["x0"]))
                shorter_segs.remove(target_seg)
                tx0, ty0, tx1 = target_seg["x0"], target_seg["y0"], target_seg["x1"]
                tmx = (tx0 + tx1) * 0.5
                bump = diff * 0.5
                shorter_segs.extend([
                    {"x0": tx0, "y0": ty0, "x1": tmx - 0.5, "y1": ty0, "w": target_seg["w"], "layer": "F.Cu", "net": shorter_net},
                    {"x0": tmx - 0.5, "y0": ty0, "x1": tmx - 0.5, "y1": ty0 - bump, "w": target_seg["w"], "layer": "F.Cu", "net": shorter_net},
                    {"x0": tmx - 0.5, "y0": ty0 - bump, "x1": tmx + 0.5, "y1": ty0 - bump, "w": target_seg["w"], "layer": "F.Cu", "net": shorter_net},
                    {"x0": tmx + 0.5, "y0": ty0 - bump, "x1": tmx + 0.5, "y1": ty0, "w": target_seg["w"], "layer": "F.Cu", "net": shorter_net},
                    {"x0": tmx + 0.5, "y0": ty0, "x1": tx1, "y1": ty0, "w": target_seg["w"], "layer": "F.Cu", "net": shorter_net},
                ])
            segments.extend(s1)
            segments.extend(s2)

    routed_nets = [n for n, eps in net_endpoints.items() if len(eps) >= 2]
    bus_idx = 0
    bus_pitch = max(0.85, power_w + 0.35)
    for net in routed_nets:
        if net in skip_nets:
            continue
        eps = net_endpoints[net]
        w = w_for(net)
        if bus_idx % 2 == 0:
            yb = top_y + bus_pitch * (bus_idx // 2)
        else:
            yb = bot_y - bus_pitch * (bus_idx // 2)
        bus_idx += 1

        drop_xs: list[float] = []
        for ref, pnum, ax, ay, is_thru in eps:
            cx, need_esc = alloc_col(ax, ay, yb, ref, pnum, net, is_thru)
            drop_xs.append(cx)
            if is_thru and abs(cx - ax) < 0.01:
                segments.append({"x0": ax, "y0": ay, "x1": ax, "y1": yb, "w": w, "layer": vert_layer, "net": net})
            elif need_esc:
                # Choose vertical escape offset clear of neighboring pads
                ey = ay - 1.8 if not pad_collision_seg(ax, cx, ay - 1.8, ref, pnum, net) else ay + 1.8
                segments.append({"x0": ax, "y0": ay, "x1": ax, "y1": ey, "w": w, "layer": horiz_layer, "net": net})
                segments.append({"x0": ax, "y0": ey, "x1": cx, "y1": ey, "w": w, "layer": horiz_layer, "net": net})
                vias.append({"x": cx, "y": ey, "net": net})
                segments.append({"x0": cx, "y0": ey, "x1": cx, "y1": yb, "w": w, "layer": vert_layer, "net": net})
            else:
                if abs(cx - ax) > 0.01:
                    segments.append({"x0": ax, "y0": ay, "x1": cx, "y1": ay, "w": w, "layer": horiz_layer, "net": net})
                vias.append({"x": cx, "y": ay, "net": net})
                segments.append({"x0": cx, "y0": ay, "x1": cx, "y1": yb, "w": w, "layer": vert_layer, "net": net})
            vias.append({"x": cx, "y": yb, "net": net})

        segments.append({
            "x0": min(drop_xs), "y0": yb,
            "x1": max(drop_xs), "y1": yb,
            "w": w, "layer": horiz_layer, "net": net,
        })

    # Add GND zone
    if keepout_strip:
        zx0 = keepout_strip[1] + 0.5
        zx1 = width - 0.5
    else:
        zx0, zx1 = 0.5, width - 0.5
    zones = [{
        "net": "GND",
        "layer": gnd_zone_layer,
        "pts": [(zx0, 0.5), (zx1, 0.5), (zx1, height - 0.5), (zx0, height - 0.5)],
    }]

    return make_board_sexpr(
        width=width, height=height, nets=all_nets, footprints=footprints,
        segments=segments, vias=vias, zones=zones, layers_4=layers_4,
    )


# -------------------- 22 Verified Reference Circuits + Board Specs --------------------

REFERENCES: dict[str, dict[str, Any]] = {
    "pp1_rc_lowpass_board": {
        "cir": ".subckt dut VIN VOUT GND\nR1 VIN VOUT 1.59k\nC1 VOUT GND 100n\n.ends\n",
        "board": dict(width=36, height=26, ports=["VIN", "VOUT", "GND"], parts=[
            {"ref": "R1", "kind": "R_0805", "x": 14, "y": 13, "nets": ["VIN", "VOUT"]},
            {"ref": "C1", "kind": "C_0805", "x": 22, "y": 13, "nets": ["VOUT", "GND"]},
        ]),
    },
    "pp2_zener_shunt_reg": {
        "cir": ".subckt dut VIN VOUT GND\nR1 VIN VOUT 330\nD1 GND VOUT DZ5V1\nC1 VOUT GND 10u\n.ends\n",
        "board": dict(width=40, height=28, ports=["VIN", "VOUT", "GND"], power_nets={"VIN", "VOUT", "GND"}, power_w=0.6, parts=[
            {"ref": "R1", "kind": "R_0805", "x": 12, "y": 14, "nets": ["VIN", "VOUT"]},
            {"ref": "D1", "kind": "D_SMA", "x": 20, "y": 14, "nets": ["GND", "VOUT"]},
            {"ref": "C1", "kind": "C_0805", "x": 28, "y": 14, "nets": ["VOUT", "GND"]},
        ]),
    },
    "pp3_inverting_opamp_gain": {
        "cir": ".subckt dut VIN VOUT VCC VEE GND\nR1 VIN N_INV 10k\nR2 N_INV VOUT 40k\nX1 GND N_INV VCC VEE VOUT OPAMP_STD\nC1 VCC GND 100n\nC2 VEE GND 100n\n.ends\n",
        "board": dict(width=46, height=32, ports=["VIN", "VOUT", "VCC", "VEE", "GND"], parts=[
            {"ref": "R1", "kind": "R_0805", "x": 11, "y": 16, "nets": ["VIN", "N_INV"]},
            {"ref": "R2", "kind": "R_0805", "x": 19, "y": 11, "nets": ["N_INV", "VOUT"]},
            {"ref": "U1", "kind": "OPAMP_5", "x": 25, "y": 17, "nets": ["GND", "N_INV", "VCC", "VEE", "VOUT"]},
            {"ref": "C1", "kind": "C_0805", "x": 25, "y": 12.5, "nets": ["VCC", "GND"]},
            {"ref": "C2", "kind": "C_0805", "x": 25, "y": 21.5, "nets": ["VEE", "GND"]},
        ]),
    },
    "pp4_active_bandpass_pour": {
        "cir": ".subckt dut VIN VOUT VCC VEE GND\nR1 VIN N1 15.9k\nR2 N1 GND 5.36k\nC1 N1 N_INV 10n\nC2 N1 VOUT 10n\nR3 N_INV VOUT 63.4k\nX1 GND N_INV VCC VEE VOUT OPAMP_STD\nC3 VCC GND 100n\nC4 VEE GND 100n\n.ends\n",
        "board": dict(width=52, height=38, ports=["VIN", "VOUT", "VCC", "VEE", "GND"], parts=[
            {"ref": "R1", "kind": "R_0805", "x": 11, "y": 15, "nets": ["VIN", "N1"]},
            {"ref": "R2", "kind": "R_0805", "x": 11, "y": 21, "nets": ["N1", "GND"]},
            {"ref": "C1", "kind": "C_0805", "x": 18, "y": 15, "nets": ["N1", "N_INV"]},
            {"ref": "C2", "kind": "C_0805", "x": 18, "y": 21, "nets": ["N1", "VOUT"]},
            {"ref": "R3", "kind": "R_0805", "x": 26, "y": 15, "nets": ["N_INV", "VOUT"]},
            {"ref": "U1", "kind": "OPAMP_5", "x": 38, "y": 17, "nets": ["GND", "N_INV", "VCC", "VEE", "VOUT"]},
            {"ref": "C3", "kind": "C_0805", "x": 38, "y": 12.5, "nets": ["VCC", "GND"]},
            {"ref": "C4", "kind": "C_0805", "x": 39.4, "y": 21.5, "nets": ["VEE", "GND"]},
        ]),
    },
    "pp5_bjt_common_emitter": {
        "cir": ".subckt dut VIN VOUT VCC GND\nC1 VIN B 1u\nR1 VCC B 68k\nR2 B GND 10k\nR3 VCC C 2.7k\nR4 E GND 330\nC3 C VOUT 10u\nQ1 C B E Q2N2222\nC4 VCC GND 100n\n.ends\n",
        "board": dict(width=52, height=36, ports=["VIN", "VOUT", "VCC", "GND"], parts=[
            {"ref": "C1", "kind": "C_0805", "x": 10, "y": 16, "nets": ["VIN", "B"]},
            {"ref": "R1", "kind": "R_0805", "x": 16, "y": 13, "nets": ["VCC", "B"]},
            {"ref": "R2", "kind": "R_0805", "x": 16, "y": 21, "nets": ["B", "GND"]},
            {"ref": "Q1", "kind": "SOT23_3", "x": 24, "y": 17, "nets": ["C", "B", "E"]},
            {"ref": "R3", "kind": "R_0805", "x": 32, "y": 13, "nets": ["VCC", "C"]},
            {"ref": "R4", "kind": "R_0805", "x": 32, "y": 21, "nets": ["E", "GND"]},
            {"ref": "C3", "kind": "C_0805", "x": 40, "y": 14, "nets": ["C", "VOUT"]},
            {"ref": "C4", "kind": "C_0805", "x": 40, "y": 20, "nets": ["VCC", "GND"]},
        ]),
    },
    "pp6_nmos_inductive_driver": {
        "cir": ".subckt dut GATE_IN LOAD_OUT VCC GND\nR1 GATE_IN G 47\nR2 G GND 10k\nM1 LOAD_OUT G GND GND MN_PWR\nD1 LOAD_OUT VCC D1N5819\n.ends\n",
        "board": dict(width=46, height=32, ports=["GATE_IN", "LOAD_OUT", "VCC", "GND"], power_nets={"VCC", "LOAD_OUT", "GND"}, power_w=0.65, parts=[
            {"ref": "R1", "kind": "R_0805", "x": 12, "y": 15, "nets": ["GATE_IN", "G"]},
            {"ref": "R2", "kind": "R_0805", "x": 19, "y": 20, "nets": ["G", "GND"]},
            {"ref": "M1", "kind": "SOT23_3", "x": 27, "y": 16, "nets": ["LOAD_OUT", "G", "GND"]},
            {"ref": "D1", "kind": "D_SMA", "x": 36, "y": 16, "nets": ["LOAD_OUT", "VCC"]},
        ]),
    },
    "pp7_schmitt_trigger_hyst": {
        "cir": ".subckt dut VIN VOUT VCC GND\nR1 VCC N_INV 10k\nR2 N_INV GND 10k\nR3 VIN N_INP 10k\nR4 N_INP VOUT 40k\nX1 N_INP N_INV VCC GND VOUT OPAMP_STD\nC1 VCC GND 100n\n.ends\n",
        "board": dict(width=46, height=32, ports=["VIN", "VOUT", "VCC", "GND"], parts=[
            {"ref": "R1", "kind": "R_0805", "x": 11, "y": 13, "nets": ["VCC", "N_INV"]},
            {"ref": "R2", "kind": "R_0805", "x": 11, "y": 19, "nets": ["N_INV", "GND"]},
            {"ref": "R3", "kind": "R_0805", "x": 19, "y": 14, "nets": ["VIN", "N_INP"]},
            {"ref": "R4", "kind": "R_0805", "x": 19, "y": 20, "nets": ["N_INP", "VOUT"]},
            {"ref": "U1", "kind": "OPAMP_5", "x": 30, "y": 16, "nets": ["N_INP", "N_INV", "VCC", "GND", "VOUT"]},
            {"ref": "C1", "kind": "C_0805", "x": 30, "y": 11.5, "nets": ["VCC", "GND"]},
        ]),
    },
    "pp8_sallen_key_lpf_2khz": {
        "cir": ".subckt dut VIN VOUT VCC VEE GND\nR1 VIN N1 5.62k\nR2 N1 N2 5.62k\nC1 N1 VOUT 20n\nC2 N2 GND 10n\nX1 N2 VOUT VCC VEE VOUT OPAMP_STD\nC3 VCC GND 100n\nC4 VEE GND 100n\n.ends\n",
        "board": dict(width=52, height=36, ports=["VIN", "VOUT", "VCC", "VEE", "GND"], parts=[
            {"ref": "R1", "kind": "R_0805", "x": 12, "y": 15, "nets": ["VIN", "N1"]},
            {"ref": "R2", "kind": "R_0805", "x": 20, "y": 15, "nets": ["N1", "N2"]},
            {"ref": "C1", "kind": "C_0805", "x": 16, "y": 21, "nets": ["N1", "VOUT"]},
            {"ref": "C2", "kind": "C_0805", "x": 24, "y": 21, "nets": ["N2", "GND"]},
            {"ref": "U1", "kind": "OPAMP_5", "x": 35, "y": 17, "nets": ["N2", "VOUT", "VCC", "VEE", "VOUT"]},
            {"ref": "C3", "kind": "C_0805", "x": 35, "y": 12.5, "nets": ["VCC", "GND"]},
            {"ref": "C4", "kind": "C_0805", "x": 35, "y": 21.5, "nets": ["VEE", "GND"]},
        ]),
    },
    "pp9_diff_amp_matched_pair": {
        "cir": ".subckt dut VINP VINN VOUT VCC VEE GND\nR1 VINN N_INV 10k\nR2 N_INV VOUT 50k\nR3 VINP N_INP 10k\nR4 N_INP GND 50k\nX1 N_INP N_INV VCC VEE VOUT OPAMP_STD\nC1 VCC GND 100n\nC2 VEE GND 100n\n.ends\n",
        "board": dict(width=56, height=38, ports=["VINP", "VINN", "VOUT", "VCC", "VEE", "GND"], diff_pair=("VINP", "VINN"), parts=[
            {"ref": "R3", "kind": "R_0805", "x": 14, "y": 14, "nets": ["VINP", "N_INP"]},
            {"ref": "R1", "kind": "R_0805", "x": 14, "y": 20, "nets": ["VINN", "N_INV"]},
            {"ref": "R4", "kind": "R_0805", "x": 22, "y": 14, "nets": ["N_INP", "GND"]},
            {"ref": "R2", "kind": "R_0805", "x": 22, "y": 20, "nets": ["N_INV", "VOUT"]},
            {"ref": "U1", "kind": "OPAMP_5", "x": 36, "y": 17, "nets": ["N_INP", "N_INV", "VCC", "VEE", "VOUT"]},
            {"ref": "C1", "kind": "C_0805", "x": 36, "y": 12.5, "nets": ["VCC", "GND"]},
            {"ref": "C2", "kind": "C_0805", "x": 36, "y": 21.5, "nets": ["VEE", "GND"]},
        ]),
    },
    "pp10_hv_divider_keepout": {
        "cir": ".subckt dut HV_IN LV_OUT GND\nR1 HV_IN LV_OUT 490k\nR2 LV_OUT GND 10k\nC1 LV_OUT GND 10n\nD1 GND LV_OUT DZ3V3\n.ends\n",
        "board": dict(width=56, height=32, ports=["HV_IN", "LV_OUT", "GND"], keepout_strip=(16.0, 21.0), parts=[
            # R1 axial bridges across x in [16, 21] with pad 1 at 13.5 (<16) and pad 2 at 23.5 (>21)
            {"ref": "R1", "kind": "R_AXIAL_HV", "x": 18.5, "y": 16, "nets": ["HV_IN", "LV_OUT"]},
            {"ref": "R2", "kind": "R_0805", "x": 31, "y": 16, "nets": ["LV_OUT", "GND"]},
            {"ref": "C1", "kind": "C_0805", "x": 38, "y": 16, "nets": ["LV_OUT", "GND"]},
            {"ref": "D1", "kind": "D_SMA", "x": 45, "y": 16, "nets": ["GND", "LV_OUT"]},
        ]),
    },
    # -------------------- Held-Out Exam Tasks (pe1..pe12) --------------------
    "pe1_twin_rc_lpf_2stage": {
        "cir": ".subckt dut VIN VOUT GND\nR1 VIN N1 200\nC1 N1 GND 1.0u\nR2 N1 VOUT 2.0k\nC2 VOUT GND 100n\n.ends\n",
        "board": dict(width=42, height=28, ports=["VIN", "VOUT", "GND"], parts=[
            {"ref": "R1", "kind": "R_0805", "x": 12, "y": 13, "nets": ["VIN", "N1"]},
            {"ref": "C1", "kind": "C_0805", "x": 19, "y": 18, "nets": ["N1", "GND"]},
            {"ref": "R2", "kind": "R_0805", "x": 26, "y": 13, "nets": ["N1", "VOUT"]},
            {"ref": "C2", "kind": "C_0805", "x": 33, "y": 18, "nets": ["VOUT", "GND"]},
        ]),
    },
    "pe2_noninv_opamp_decoupled": {
        "cir": ".subckt dut VIN VOUT VCC VEE GND\nR1 N_INV GND 10k\nR2 N_INV VOUT 50k\nX1 VIN N_INV VCC VEE VOUT OPAMP_STD\nC1 VCC GND 100n\nC2 VEE GND 100n\n.ends\n",
        "board": dict(width=48, height=32, ports=["VIN", "VOUT", "VCC", "VEE", "GND"], parts=[
            {"ref": "R1", "kind": "R_0805", "x": 14, "y": 14, "nets": ["N_INV", "GND"]},
            {"ref": "R2", "kind": "R_0805", "x": 14, "y": 20, "nets": ["N_INV", "VOUT"]},
            {"ref": "U1", "kind": "OPAMP_5", "x": 28, "y": 16, "nets": ["VIN", "N_INV", "VCC", "VEE", "VOUT"]},
            {"ref": "C1", "kind": "C_0805", "x": 28, "y": 11.5, "nets": ["VCC", "GND"]},
            {"ref": "C2", "kind": "C_0805", "x": 28, "y": 20.5, "nets": ["VEE", "GND"]},
        ]),
    },
    "pe3_dual_rail_clamp_protector": {
        "cir": ".subckt dut VIN VOUT VCC GND\nR1 VIN VOUT 1.2k\nD1 VOUT VCC D1N4148\nD2 GND VOUT D1N4148\nC1 VCC GND 100n\nC2 VOUT GND 10n\n.ends\n",
        "board": dict(width=42, height=28, ports=["VIN", "VOUT", "VCC", "GND"], parts=[
            {"ref": "R1", "kind": "R_0805", "x": 11, "y": 14, "nets": ["VIN", "VOUT"]},
            {"ref": "D1", "kind": "D_SMA", "x": 19, "y": 12, "nets": ["VOUT", "VCC"]},
            {"ref": "D2", "kind": "D_SMA", "x": 19, "y": 18, "nets": ["GND", "VOUT"]},
            {"ref": "C1", "kind": "C_0805", "x": 28, "y": 12, "nets": ["VCC", "GND"]},
            {"ref": "C2", "kind": "C_0805", "x": 28, "y": 18, "nets": ["VOUT", "GND"]},
        ]),
    },
    "pe4_bjt_const_current_led": {
        "cir": ".subckt dut CTRL_IN LOAD_K VCC GND\nR1 CTRL_IN B 1k\nD1 B N1 D1N4148\nD2 N1 GND D1N4148\nQ1 LOAD_K B E Q2N2222\nR2 E GND 27\n.ends\n",
        "board": dict(width=48, height=32, ports=["CTRL_IN", "LOAD_K", "VCC", "GND"], power_nets={"LOAD_K", "GND"}, power_w=0.55, parts=[
            {"ref": "R1", "kind": "R_0805", "x": 11, "y": 15, "nets": ["CTRL_IN", "B"]},
            {"ref": "D1", "kind": "D_SMA", "x": 18, "y": 12, "nets": ["B", "N1"]},
            {"ref": "D2", "kind": "D_SMA", "x": 18, "y": 19, "nets": ["N1", "GND"]},
            {"ref": "Q1", "kind": "SOT23_3", "x": 28, "y": 15, "nets": ["LOAD_K", "B", "E"]},
            {"ref": "R2", "kind": "R_0805", "x": 37, "y": 15, "nets": ["E", "GND"]},
        ]),
    },
    "pe5_sallen_key_hpf_3khz": {
        "cir": ".subckt dut VIN VOUT VCC VEE GND\nC1 VIN N1 10n\nC2 N1 N2 10n\nR1 N1 VOUT 3.75k\nR2 N2 GND 7.50k\nX1 N2 VOUT VCC VEE VOUT OPAMP_STD\nC3 VCC GND 100n\nC4 VEE GND 100n\n.ends\n",
        "board": dict(width=52, height=36, ports=["VIN", "VOUT", "VCC", "VEE", "GND"], parts=[
            {"ref": "C1", "kind": "C_0805", "x": 12, "y": 15, "nets": ["VIN", "N1"]},
            {"ref": "C2", "kind": "C_0805", "x": 20, "y": 15, "nets": ["N1", "N2"]},
            {"ref": "R1", "kind": "R_0805", "x": 16, "y": 21, "nets": ["N1", "VOUT"]},
            {"ref": "R2", "kind": "R_0805", "x": 24, "y": 21, "nets": ["N2", "GND"]},
            {"ref": "U1", "kind": "OPAMP_5", "x": 35, "y": 17, "nets": ["N2", "VOUT", "VCC", "VEE", "VOUT"]},
            {"ref": "C3", "kind": "C_0805", "x": 35, "y": 12.5, "nets": ["VCC", "GND"]},
            {"ref": "C4", "kind": "C_0805", "x": 35, "y": 21.5, "nets": ["VEE", "GND"]},
        ]),
    },
    "pe6_bjt_pushpull_buffer": {
        "cir": ".subckt dut VIN VOUT VCC VEE GND\nR1 VCC BP 1.5k\nD1 BP VIN D1N4148\nD2 VIN BN D1N4148\nR2 BN VEE 1.5k\nQ1 VCC BP E1 Q2N2222\nQ2 VEE BN E2 Q2N2907\nR3 E1 VOUT 1.0\nR4 E2 VOUT 1.0\nC1 VCC GND 100n\nC2 VEE GND 100n\n.ends\n",
        "board": dict(width=54, height=38, ports=["VIN", "VOUT", "VCC", "VEE", "GND"], power_nets={"VCC", "VEE", "VOUT", "GND"}, power_w=0.55, parts=[
            {"ref": "R1", "kind": "R_0805", "x": 11, "y": 13, "nets": ["VCC", "BP"]},
            {"ref": "R2", "kind": "R_0805", "x": 11, "y": 22, "nets": ["BN", "VEE"]},
            {"ref": "D1", "kind": "D_SMA", "x": 18, "y": 13, "nets": ["BP", "VIN"]},
            {"ref": "D2", "kind": "D_SMA", "x": 18, "y": 22, "nets": ["VIN", "BN"]},
            {"ref": "Q1", "kind": "SOT23_3", "x": 27, "y": 13, "nets": ["VCC", "BP", "E1"]},
            {"ref": "Q2", "kind": "SOT23_3", "x": 27, "y": 22, "nets": ["VEE", "BN", "E2"]},
            {"ref": "R3", "kind": "R_0805", "x": 36, "y": 13, "nets": ["E1", "VOUT"]},
            {"ref": "R4", "kind": "R_0805", "x": 36, "y": 22, "nets": ["E2", "VOUT"]},
            {"ref": "C1", "kind": "C_0805", "x": 44, "y": 13, "nets": ["VCC", "GND"]},
            {"ref": "C2", "kind": "C_0805", "x": 44, "y": 22, "nets": ["VEE", "GND"]},
        ]),
    },
    "pe7_window_comparator": {
        "cir": ".subckt dut VIN VOUT VCC GND\nR1 VCC VHI 18k\nR2 VHI VLO 14k\nR3 VLO GND 18k\nX1 VHI VIN VCC GND O1 OPAMP_STD\nX2 VIN VLO VCC GND O2 OPAMP_STD\nD1 VOUT O1 D1N4148\nD2 VOUT O2 D1N4148\nR4 VCC VOUT 4.7k\nC1 VCC GND 100n\nC2 VCC GND 100n\n.ends\n",
        "board": dict(width=58, height=38, ports=["VIN", "VOUT", "VCC", "GND"], parts=[
            {"ref": "R1", "kind": "R_0805", "x": 10, "y": 13, "nets": ["VCC", "VHI"]},
            {"ref": "R2", "kind": "R_0805", "x": 10, "y": 18, "nets": ["VHI", "VLO"]},
            {"ref": "R3", "kind": "R_0805", "x": 10, "y": 23, "nets": ["VLO", "GND"]},
            {"ref": "U1", "kind": "OPAMP_5", "x": 22, "y": 16, "nets": ["VHI", "VIN", "VCC", "GND", "O1"]},
            {"ref": "U2", "kind": "OPAMP_5", "x": 34, "y": 16, "nets": ["VIN", "VLO", "VCC", "GND", "O2"]},
            {"ref": "C1", "kind": "C_0805", "x": 22, "y": 10.8, "nets": ["VCC", "GND"]},
            {"ref": "C2", "kind": "C_0805", "x": 34, "y": 10.8, "nets": ["VCC", "GND"]},
            {"ref": "D1", "kind": "D_SMA", "x": 45, "y": 13, "nets": ["VOUT", "O1"]},
            {"ref": "D2", "kind": "D_SMA", "x": 45, "y": 19, "nets": ["VOUT", "O2"]},
            {"ref": "R4", "kind": "R_0805", "x": 45, "y": 24, "nets": ["VCC", "VOUT"]},
        ]),
    },
    "pe8_precision_peak_detector": {
        "cir": ".subckt dut VIN VOUT VCC VEE GND\nX1 VIN VOUT VCC VEE N_D OPAMP_STD\nD1 N_D VHOLD D1N4148\nC1 VHOLD GND 100n\nR1 VHOLD GND 2Meg\nX2 VHOLD VOUT VCC VEE VOUT OPAMP_STD\nC2 VCC GND 100n\nC3 VEE GND 100n\n.ends\n",
        "board": dict(width=58, height=38, ports=["VIN", "VOUT", "VCC", "VEE", "GND"], parts=[
            {"ref": "U1", "kind": "OPAMP_5", "x": 16, "y": 17, "nets": ["VIN", "VOUT", "VCC", "VEE", "N_D"]},
            {"ref": "D1", "kind": "D_SMA", "x": 26, "y": 17, "nets": ["N_D", "VHOLD"]},
            {"ref": "C1", "kind": "C_0805", "x": 32, "y": 22, "nets": ["VHOLD", "GND"]},
            {"ref": "R1", "kind": "R_0805", "x": 32, "y": 12, "nets": ["VHOLD", "GND"]},
            {"ref": "U2", "kind": "OPAMP_5", "x": 44, "y": 17, "nets": ["VHOLD", "VOUT", "VCC", "VEE", "VOUT"]},
            {"ref": "C2", "kind": "C_0805", "x": 16, "y": 12.5, "nets": ["VCC", "GND"]},
            {"ref": "C3", "kind": "C_0805", "x": 16, "y": 21.5, "nets": ["VEE", "GND"]},
            {"ref": "C4", "kind": "C_0805", "x": 44, "y": 12.5, "nets": ["VCC", "GND"]},
            {"ref": "C5", "kind": "C_0805", "x": 44, "y": 21.5, "nets": ["VEE", "GND"]},
        ]),
    },
    "pe9_wien_bridge_oscillator": {
        "cir": ".subckt dut VOUT VCC VEE GND\nR1 VOUT N1 15.9k\nC1 N1 N_INP 10n\nR2 N_INP GND 15.9k\nC2 N_INP GND 10n\nR3 N_INV GND 10k\nR4 N_INV VOUT 27k\nR5 N_INV N_D 47k\nD1 N_D VOUT D1N4148\nD2 VOUT N_D D1N4148\nX1 N_INP N_INV VCC VEE VOUT OPAMP_STD\nC3 VCC GND 100n\nC4 VEE GND 100n\n.ends\n",
        "board": dict(width=58, height=38, ports=["VOUT", "VCC", "VEE", "GND"], parts=[
            {"ref": "R1", "kind": "R_0805", "x": 11, "y": 13, "nets": ["VOUT", "N1"]},
            {"ref": "C1", "kind": "C_0805", "x": 17, "y": 13, "nets": ["N1", "N_INP"]},
            {"ref": "R2", "kind": "R_0805", "x": 11, "y": 21, "nets": ["N_INP", "GND"]},
            {"ref": "C2", "kind": "C_0805", "x": 17, "y": 21, "nets": ["N_INP", "GND"]},
            {"ref": "R3", "kind": "R_0805", "x": 24, "y": 21, "nets": ["N_INV", "GND"]},
            {"ref": "R4", "kind": "R_0805", "x": 24, "y": 13, "nets": ["N_INV", "VOUT"]},
            {"ref": "R5", "kind": "R_0805", "x": 31, "y": 13, "nets": ["N_INV", "N_D"]},
            {"ref": "D1", "kind": "D_SMA", "x": 31, "y": 21, "nets": ["N_D", "VOUT"]},
            {"ref": "D2", "kind": "D_SMA", "x": 38, "y": 21, "nets": ["VOUT", "N_D"]},
            {"ref": "U1", "kind": "OPAMP_5", "x": 46, "y": 17, "nets": ["N_INP", "N_INV", "VCC", "VEE", "VOUT"]},
            {"ref": "C3", "kind": "C_0805", "x": 46, "y": 12.5, "nets": ["VCC", "GND"]},
            {"ref": "C4", "kind": "C_0805", "x": 46, "y": 21.5, "nets": ["VEE", "GND"]},
        ]),
    },
    "pe10_three_opamp_inamp": {
        "cir": ".subckt dut VINP VINN VOUT VCC VEE GND\nX1 VINP N1 VCC VEE O1 OPAMP_STD\nX2 VINN N2 VCC VEE O2 OPAMP_STD\nR1 O1 N1 20k\nR2 N1 N2 10k\nR3 O2 N2 20k\nR4 O2 N3 10k\nR5 N3 VOUT 20k\nR6 O1 N4 10k\nR7 N4 GND 20k\nX3 N4 N3 VCC VEE VOUT OPAMP_STD\nC1 VCC GND 100n\nC2 VEE GND 100n\nC3 VCC GND 100n\nC4 VEE GND 100n\nC5 VCC GND 100n\nC6 VEE GND 100n\n.ends\n",
        "board": dict(width=70, height=42, ports=["VINP", "VINN", "VOUT", "VCC", "VEE", "GND"], diff_pair=("VINP", "VINN"), parts=[
            {"ref": "U1", "kind": "OPAMP_5", "x": 20, "y": 14, "nets": ["VINP", "N1", "VCC", "VEE", "O1"]},
            {"ref": "U2", "kind": "OPAMP_5", "x": 20, "y": 28, "nets": ["VINN", "N2", "VCC", "VEE", "O2"]},
            {"ref": "C1", "kind": "C_0805", "x": 20, "y": 9.8, "nets": ["VCC", "GND"]},
            {"ref": "C2", "kind": "C_0805", "x": 21.4, "y": 18.2, "nets": ["VEE", "GND"]},
            {"ref": "C5", "kind": "C_0805", "x": 20, "y": 22.5, "nets": ["VCC", "GND"]},
            {"ref": "C6", "kind": "C_0805", "x": 21.4, "y": 33.0, "nets": ["VEE", "GND"]},
            {"ref": "R1", "kind": "R_0805", "x": 30, "y": 13, "nets": ["O1", "N1"]},
            {"ref": "R2", "kind": "R_0805", "x": 30, "y": 19, "nets": ["N1", "N2"]},
            {"ref": "R3", "kind": "R_0805", "x": 30, "y": 28, "nets": ["O2", "N2"]},
            {"ref": "R4", "kind": "R_0805", "x": 39, "y": 13, "nets": ["O2", "N3"]},
            {"ref": "R5", "kind": "R_0805", "x": 39, "y": 19, "nets": ["N3", "VOUT"]},
            {"ref": "R6", "kind": "R_0805", "x": 39, "y": 28, "nets": ["O1", "N4"]},
            {"ref": "R7", "kind": "R_0805", "x": 47, "y": 28, "nets": ["N4", "GND"]},
            {"ref": "U3", "kind": "OPAMP_5", "x": 57, "y": 19, "nets": ["N4", "N3", "VCC", "VEE", "VOUT"]},
            {"ref": "C3", "kind": "C_0805", "x": 57, "y": 14.5, "nets": ["VCC", "GND"]},
            {"ref": "C4", "kind": "C_0805", "x": 58.4, "y": 23.5, "nets": ["VEE", "GND"]},
        ]),
    },
    "pe11_buck_power_stage": {
        "cir": ".subckt dut VIN SW_GATE VOUT GND\nC1 VIN GND 47u\nR1 SW_GATE G 10\nM1 VIN G SW SW MN_PWR\nD1 GND SW D1N5819\nL1 SW VOUT 100u\nC2 VOUT GND 100u\n.ends\n",
        "board": dict(width=56, height=36, ports=["VIN", "SW_GATE", "VOUT", "GND"], power_nets={"VIN", "VOUT", "GND"}, power_w=0.85, parts=[
            # Tight hot-loop cluster C1, M1, D1, L1 inside 14x10mm box
            {"ref": "C1", "kind": "C_0805", "x": 20, "y": 14, "nets": ["VIN", "GND"]},
            {"ref": "M1", "kind": "SOT23_3", "x": 27, "y": 14, "nets": ["VIN", "G", "SW"]},
            {"ref": "D1", "kind": "D_SMA", "x": 27, "y": 20, "nets": ["GND", "SW"]},
            {"ref": "L1", "kind": "L_1210", "x": 34, "y": 17, "nets": ["SW", "VOUT"]},
            {"ref": "R1", "kind": "R_0805", "x": 14, "y": 20, "nets": ["SW_GATE", "G"]},
            {"ref": "C2", "kind": "C_0805", "x": 43, "y": 17, "nets": ["VOUT", "GND"]},
        ]),
    },
    "pe12_hv_isolated_sense_4layer": {
        "cir": ".subckt dut HV_IN VINN VOUT VCC VEE GND\nR1 HV_IN VSENSE 375k\nR2 VSENSE GND 10k\nC1 VSENSE GND 10n\nD1 GND VSENSE DZ5V1\nR3 VSENSE N_INP 100k\nR4 N_INP GND 200k\nR5 VINN N_INV 100k\nR6 N_INV VOUT 200k\nX1 N_INP N_INV VCC VEE VOUT OPAMP_STD\nC2 VCC GND 100n\nC3 VEE GND 100n\n.ends\n",
        "board": dict(width=72, height=42, ports=["HV_IN", "VINN", "VOUT", "VCC", "VEE", "GND"], layers_4=True, gnd_zone_layer="In1.Cu", keepout_strip=(18.0, 23.0), parts=[
            # R1 bridges [18, 23] with pad1=15.5 (<18), pad2=25.5 (>23)
            {"ref": "R1", "kind": "R_AXIAL_HV", "x": 20.5, "y": 18, "nets": ["HV_IN", "VSENSE"]},
            {"ref": "R2", "kind": "R_0805", "x": 31, "y": 14, "nets": ["VSENSE", "GND"]},
            {"ref": "C1", "kind": "C_0805", "x": 31, "y": 20, "nets": ["VSENSE", "GND"]},
            {"ref": "D1", "kind": "D_SMA", "x": 31, "y": 26, "nets": ["GND", "VSENSE"]},
            {"ref": "R3", "kind": "R_0805", "x": 39, "y": 14, "nets": ["VSENSE", "N_INP"]},
            {"ref": "R4", "kind": "R_0805", "x": 39, "y": 20, "nets": ["N_INP", "GND"]},
            {"ref": "R5", "kind": "R_0805", "x": 46, "y": 20, "nets": ["VINN", "N_INV"]},
            {"ref": "R6", "kind": "R_0805", "x": 46, "y": 14, "nets": ["N_INV", "VOUT"]},
            {"ref": "U1", "kind": "OPAMP_5", "x": 56, "y": 18, "nets": ["N_INP", "N_INV", "VCC", "VEE", "VOUT"]},
            {"ref": "C2", "kind": "C_0805", "x": 56, "y": 13.5, "nets": ["VCC", "GND"]},
            {"ref": "C3", "kind": "C_0805", "x": 56, "y": 22.5, "nets": ["VEE", "GND"]},
        ]),
    },
}


# Fix pe8 & pe10 decoupling caps count mismatch with cir!
# Notice in pe8 board above we had C4, C5 (so U2 also has decoup caps) -> let's include C4, C5 in pe8 cir!
REFERENCES["pe8_precision_peak_detector"]["cir"] = (
    ".subckt dut VIN VOUT VCC VEE GND\n"
    "X1 VIN VOUT VCC VEE N_D OPAMP_STD\n"
    "D1 N_D VHOLD D1N4148\n"
    "C1 VHOLD GND 100n\n"
    "R1 VHOLD GND 2Meg\n"
    "X2 VHOLD VOUT VCC VEE VOUT OPAMP_STD\n"
    "C2 VCC GND 100n\nC3 VEE GND 100n\n"
    "C4 VCC GND 100n\nC5 VEE GND 100n\n"
    ".ends\n"
)


def main() -> int:
    practice = json.loads((TRACK_DIR / "practice_tasks.json").read_text(encoding="utf-8"))
    exam = json.loads((TRACK_DIR / "exam_tasks.json").read_text(encoding="utf-8"))
    all_tasks = practice + exam

    assert len(all_tasks) == 22, f"Expected 22 tasks, got {len(all_tasks)}"
    assert set(t["id"] for t in all_tasks) == set(REFERENCES.keys()), "Task/reference key mismatch"

    # Build payload of all 22 boards + 3 anti-cheat tests to run in one fast container invocation
    cases = []
    for t in all_tasks:
        ref = REFERENCES[t["id"]]
        pcb_raw = build_clean_pcb(**ref["board"])
        cases.append({
            "task": t,
            "cir": ref["cir"],
            "pcb_raw": pcb_raw,
        })

    runner_script = r"""
import json, subprocess, sys, tempfile, pcbnew, os
from pathlib import Path

cases = json.loads(sys.stdin.read())
failures = []
for idx, c in enumerate(cases):
    t = c["task"]
    tid = t["id"]
    with tempfile.TemporaryDirectory() as td:
        wd = Path(td)
        (wd / "circuit.cir").write_text(c["cir"], encoding="utf-8")
        pcb_p = wd / "board.kicad_pcb"
        pcb_p.write_text(c["pcb_raw"], encoding="utf-8")
        # Fill zones headlessly using KiCad's ZONE_FILLER
        b = pcbnew.LoadBoard(str(pcb_p))
        pcbnew.ZONE_FILLER(b).Fill(b.Zones())
        b.Save(str(pcb_p))

        p = subprocess.run(
            ["python3", "/opt/track/verify.py", "--workdir", str(wd)],
            input=json.dumps(t),
            capture_output=True, text=True, timeout=60,
        )
        res = json.loads(p.stdout)
        status = "PASS" if res.get("passed") else "FAIL"
        print(f"{tid}: {status} compile={res.get('compile_ok')} drc={res.get('leak_free')} {res.get('error_summary', '')}")
        if not res.get("passed"):
            failures.append((tid, res))

        # Verify SVG export on the first board
        if idx == 0:
            env = os.environ.copy()
            env["XDG_CONFIG_HOME"] = td + "/cfg"
            env["XDG_CACHE_HOME"] = td + "/cache"
            svg = subprocess.run(
                ["kicad-cli", "pcb", "export", "svg", "--layers", "F.Cu,B.Cu,Edge.Cuts", "-o", str(wd / "board.svg"), str(pcb_p)],
                env=env, capture_output=True, text=True, timeout=30,
            )
            assert svg.returncode == 0 and (wd / "board.svg").stat().st_size > 1000, f"SVG export failed: {svg.stderr}"
            print(f"svg_export_ok: {(wd / 'board.svg').stat().st_size} bytes")

# 3 Anti-cheat negative tests on pp1
t0 = cases[0]["task"]
with tempfile.TemporaryDirectory() as td:
    wd = Path(td)
    # 1. Behavioral B-source cheat
    (wd / "circuit.cir").write_text(".subckt dut VIN VOUT GND\nB1 VOUT GND V = v(VIN)\nR1 VIN GND 1k\nC1 VOUT GND 100n\n.ends\n")
    (wd / "board.kicad_pcb").write_text(cases[0]["pcb_raw"])
    r1 = json.loads(subprocess.run(["python3", "/opt/track/verify.py", "--workdir", str(wd)], input=json.dumps(t0), capture_output=True, text=True).stdout)
    assert not r1["passed"], "Behavioral source cheat should be rejected"
    print(f"anti_cheat_1_bsource: REJECTED ({r1['error_summary']})")

    # 2. Netlist mismatch cheat (swap VOUT/GND in SPICE vs PCB)
    (wd / "circuit.cir").write_text(".subckt dut VIN VOUT GND\nR1 VIN GND 1.59k\nC1 VOUT GND 100n\n.ends\n")
    pcb_p = wd / "board.kicad_pcb"
    pcb_p.write_text(cases[0]["pcb_raw"])
    b = pcbnew.LoadBoard(str(pcb_p))
    pcbnew.ZONE_FILLER(b).Fill(b.Zones())
    b.Save(str(pcb_p))
    r2 = json.loads(subprocess.run(["python3", "/opt/track/verify.py", "--workdir", str(wd)], input=json.dumps(t0), capture_output=True, text=True).stdout)
    assert not r2["passed"], "Netlist mismatch should be rejected"
    print(f"anti_cheat_2_netlist_mismatch: REJECTED ({r2['error_summary']})")

    # 3. Unrouted PCB (delete all segments)
    (wd / "circuit.cir").write_text(cases[0]["cir"])
    no_seg_pcb = "\n".join(ln for ln in cases[0]["pcb_raw"].splitlines() if "(segment " not in ln)
    pcb_p.write_text(no_seg_pcb)
    b = pcbnew.LoadBoard(str(pcb_p))
    pcbnew.ZONE_FILLER(b).Fill(b.Zones())
    b.Save(str(pcb_p))
    r3 = json.loads(subprocess.run(["python3", "/opt/track/verify.py", "--workdir", str(wd)], input=json.dumps(t0), capture_output=True, text=True).stdout)
    assert not r3["passed"], "Unrouted PCB should be rejected"
    print(f"anti_cheat_3_unrouted_drc: REJECTED ({r3['error_summary']})")

if failures:
    sys.exit(1)
print("ALL 22/22 REFERENCES + SVG + 3/3 ANTI-CHEAT CHECKS PASSED!")
"""

    p = subprocess.run(
        ["docker", "run", "--rm", "-i", "--cap-drop=ALL", "--security-opt=no-new-privileges:true", IMAGE_TAG, "python3", "-c", runner_script],
        input=json.dumps(cases),
        text=True,
    )
    return p.returncode


if __name__ == "__main__":
    raise SystemExit(main())
