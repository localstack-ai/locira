/* Locira v3.1 — Universal Mind's Eye Studio
 * Procedural Three.js CAD + 3D Thermal engine, HiDPI 2D engineering cutaway/isometric/chart
 * renderer, interactive cross-highlighting legend, and live SSE viewport sync.
 */

let currentEntry = "model:transmission-1st";
let currentData = null;
let currentMode = "cutaway"; // "cutaway" | "iso" | "3d"
let hoveredId = null;
let hitBoxes2D = [];
let chartScrub = null; // { chartX0, chartX1, chartY0, chartY1, durationS, plotMin, plotMax, series }
let scrubFrac = null;
let fetchAbort = null;
let threeCtx = null;
let sharedRenderer = null;
let sharedCanvasWired = false;

// Interactive orbit state persisted across SSE rebuild stages so camera stays steady!
const camState = {
  azim: 0.92,
  elev: 0.30,
  zoom: 1.0,
  autoOrbit: true,
  dragging: false,
  lastX: 0,
  lastY: 0,
};

const CURVE_COLORS = ["#fb923c", "#f43f5e", "#fbbf24", "#38bdf8", "#34d399", "#a78bfa", "#f472b6", "#22d3ee"];

// ------------------------- Utilities -------------------------
function escHtml(s) {
  return String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
}

function hexToRgb(hex) {
  const h = String(hex || "#94a3b8").replace("#", "");
  if (h.length !== 6) return [148, 163, 184];
  return [parseInt(h.slice(0, 2), 16) || 0, parseInt(h.slice(2, 4), 16) || 0, parseInt(h.slice(4, 6), 16) || 0];
}

function shadeHex(hex, f) {
  const [r, g, b] = hexToRgb(hex);
  const c = (v) => Math.max(0, Math.min(255, Math.round(v * f)));
  return `rgb(${c(r)},${c(g)},${c(b)})`;
}

function rgbaHex(hex, a) {
  const [r, g, b] = hexToRgb(hex);
  return `rgba(${r},${g},${b},${a})`;
}

function thermalRgb(tempC, isClamped, tMin = 10, tMax = 250) {
  if (isClamped) return [34, 211, 238];
  const span = Math.max(20, tMax - tMin);
  const t = Math.max(0, Math.min(1, (tempC - tMin) / span));
  if (t < 0.25) {
    const u = t / 0.25;
    return [Math.round(56 + u * 120), Math.round(45 + u * 20), Math.round(135 - u * 60)];
  }
  if (t < 0.5) {
    const u = (t - 0.25) / 0.25;
    return [Math.round(176 + u * 44), Math.round(65 + u * 48), Math.round(75 - u * 35)];
  }
  if (t < 0.78) {
    const u = (t - 0.5) / 0.28;
    return [Math.round(220 + u * 28), Math.round(113 + u * 35), Math.round(40 - u * 18)];
  }
  const u = (t - 0.78) / 0.22;
  return [Math.round(248 + u * 7), Math.round(148 + u * 82), Math.round(22 + u * 62)];
}

function thermalHex(tempC, isClamped, tMin = 10, tMax = 250) {
  const [r, g, b] = thermalRgb(tempC, isClamped, tMin, tMax);
  return "#" + [r, g, b].map((v) => Math.max(0, Math.min(255, v)).toString(16).padStart(2, "0")).join("");
}

function inferUnit(graph) {
  if (!graph || !graph.nodes) return "";
  const id = (graph.id || "").toLowerCase();
  if (id.includes("cardio")) return "mmHg";
  if (id.includes("hyd") || id.includes("pressure")) return "bar";
  if (id.includes("diode") || id.includes("lc_") || id.includes("rc_")) return "V";
  if (id.includes("suspension")) return "m/s";
  const doms = graph.nodes.map((n) => String(n.domain || "").toLowerCase());
  if (graph.spatial_layers && graph.spatial_layers.length) return "°C";
  if (doms.some((d) => d.includes("thermal"))) return "°C";
  if (doms.some((d) => d.includes("hydraulic"))) return "bar";
  if (doms.some((d) => d.includes("electrical"))) return "V";
  return "";
}

function isBadSeverity(sev) {
  return sev === "fatal" || sev === "warning";
}

function setHighlight(id) {
  if (hoveredId === id) return;
  hoveredId = id;
  document.querySelectorAll(".legend-item").forEach((el) => {
    el.classList.toggle("is-hi", !!id && el.dataset.id === id);
  });
  if (currentMode !== "3d") {
    render2DView();
  } else if (threeCtx && threeCtx.updateHighlight) {
    threeCtx.updateHighlight(id);
  }
}

function showTooltip(x, y, html) {
  const tt = document.getElementById("stage-tooltip");
  if (!tt) return;
  if (!html) {
    tt.classList.add("hidden");
    return;
  }
  tt.innerHTML = html;
  tt.classList.remove("hidden");
  const box = document.getElementById("stage-box").getBoundingClientRect();
  const tx = Math.min(box.width - 250, Math.max(10, x + 14));
  const ty = Math.min(box.height - 96, Math.max(10, y + 14));
  tt.style.left = `${tx}px`;
  tt.style.top = `${ty}px`;
}

function syncDropdownToData(d) {
  const sel = document.getElementById("demo-select");
  if (!sel || !d) return;
  const key = d.kind === "univ" ? `univ:${d.name}` : `model:${d.name}`;
  const mapping = {
    "model:auto_trans_firstgear": "model:transmission-1st",
    "model:auto_trans_directdrive": "model:transmission-direct",
    "model:auto_trans_reverse": "model:transmission-reverse",
    "model:auto_trans_bindupfault": "model:transmission-bindup",
    "model:manual_parallel_gearbox": "model:manual-gearbox",
    "model:novel_coaxial_torque_splitter": "model:novel-splitter",
    "model:hydraulic_press": "model:hydraulic-press",
    "model:heui_injector": "model:heui-injector",
    "model:heui_low_icp_fault": "model:heui-fault",
    "univ:heui_normal": "univ:heui-normal",
    "univ:heui_low_icp_fault": "univ:heui-low-icp",
    "univ:steak_drycastiron": "univ:steak-dry",
    "univ:steak_wetsurfacefault": "univ:steak-wet",
    "univ:steak_thinpancollapse": "univ:steak-thin-pan",
    "univ:universal_trans_btrue_ctrue": "univ:trans-bindup",
    "univ:snubber_hydraulic_true": "univ:hyd-snubber",
    "univ:snubber_electrical_true": "univ:rc-snubber",
    "univ:perpetual_motion_fault": "univ:perpetual-fault",
  };
  const target = mapping[key] || key;
  for (const opt of sel.options) {
    if (opt.value === target) {
      sel.value = target;
      currentEntry = target;
      break;
    }
  }
}

function updateExportLink() {
  const a = document.getElementById("btn-export-png");
  if (!a) return;
  const view = currentMode === "iso" ? "isometric" : "cutaway";
  a.href = `/v3/active/picture?view=${view}&width=1280&height=720&t=${Date.now()}`;
}

function updateStageTitle(d) {
  const el = document.getElementById("stage-title");
  if (!el || !d) return;
  if (d.kind === "univ") {
    el.textContent = d.graph?.name || d.name;
  } else {
    el.textContent = d.model?.name || d.scene?.model_name || d.name;
  }
  const hint = document.getElementById("stage-hint");
  if (hint) {
    hint.textContent = currentMode === "3d"
      ? "Drag to orbit · Scroll to zoom · Hover parts for details"
      : d.kind === "univ" && d.graph?.spatial_layers?.length
        ? "Hover chart to scrub values · Hover legend to highlight layer"
        : "Hover any part or legend item for specs";
  }
}

// ------------------------- API & Health -------------------------
async function refreshHealth() {
  try {
    const res = await fetch("/v3/health");
    const h = await res.json();
    document.getElementById("health-pill").textContent =
      `v3.1 Ready · ${h.archetypes} arch · ${h.edges} edges · ${h.analogies} analogies · ${h.hypotheses} hyp · 0 MB VRAM`;
  } catch (_) {}
}

function appendStream(tag, msg, cls = "") {
  const el = document.getElementById("stream-out");
  const hint = el.querySelector(".empty-hint");
  if (hint) hint.remove();
  const div = document.createElement("div");
  div.className = `item ${cls}`;
  div.innerHTML = `<strong>[${escHtml(tag)}]</strong> ${escHtml(msg)}`;
  el.prepend(div);
  while (el.children.length > 35) el.removeChild(el.lastChild);
}

async function loadSelection(entry) {
  if (fetchAbort) fetchAbort.abort();
  fetchAbort = new AbortController();
  const signal = fetchAbort.signal;
  currentEntry = entry;
  const [kind, name] = entry.split(":");
  try {
    if (kind === "univ") {
      const res = await fetch("/v3/universal/simulate", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ scenario: name }),
        signal,
      });
      const d = await res.json();
      currentData = { kind: "univ", name, ...d };
      renderUniversalSummary(d);
      renderLegend(currentData);
      await updateViewport();
    } else {
      const res = await fetch(`/v3/demos/${encodeURIComponent(name)}`, { signal });
      const d = await res.json();
      currentData = { kind: "model", name, ...d };
      renderKinematicsAndViolations(d);
      renderLegend(currentData);
      await updateViewport();
    }
  } catch (err) {
    if (err.name !== "AbortError") console.error(err);
  }
}

// ------------------------- Metrics & Violations -------------------------
function renderUniversalSummary(d) {
  const t = d.trace;
  const g = d.graph;
  const unit = inferUnit(g);
  const keys = g && g.spatial_layers && g.spatial_layers.length
    ? g.spatial_layers.map((l) => l.node_id)
    : Object.keys(t.peak_efforts).slice(0, 4);
  const extras = keys
    .filter((k) => t.peak_efforts[k] !== undefined)
    .map((k) => `<span class="metric-chip">${escHtml(k)}_peak <strong>${t.peak_efforts[k].toFixed(1)}${unit ? " " + unit : ""}</strong></span>`)
    .join("");
  document.getElementById("kin-strip").innerHTML = `
    <span class="metric-chip ${t.valid ? "chip-ok" : "chip-bad"}">${t.valid ? "PASS" : "FAULT"}</span>
    ${extras}
    <span class="metric-chip ${t.scap.valid ? "" : "chip-bad"}">SCAP <strong>${t.scap.valid ? "OK" : "CONFLICT"}</strong></span>
    <span class="metric-chip ${t.exergy.valid ? "" : "chip-warn"}">Exergy <strong>${t.exergy.valid ? "OK" : "ISSUE"}</strong></span>
    <span class="metric-chip">Time <strong>${t.latency_us} µs</strong></span>
  `;
  const allV = [
    ...t.scap.violations.map((v) => ({ kind: "SCAP", ...v })),
    ...t.exergy.violations.map((v) => ({ kind: "EXERGY", ...v })),
  ];
  const el = document.getElementById("violations-out");
  el.innerHTML = allV.length
    ? allV.map((v) => `<div class="item ${v.severity === "fatal" ? "err" : v.severity === "warning" ? "warn" : ""}"><strong>[${escHtml(v.kind)}] ${escHtml(v.code)}</strong>: ${escHtml(v.message)}</div>`).join("")
    : `<div class="badge-ok">SCAP causality &amp; 1st/2nd Law Exergy checks passed.</div>`;
}

function renderKinematicsAndViolations(d) {
  const k = d.physics.kinematics;
  const ratio = k.overall_ratio == null ? "UNCONSTRAINED" : `${k.overall_ratio >= 0 ? "+" : ""}${k.overall_ratio.toFixed(2)}:1`;
  document.getElementById("kin-strip").innerHTML = `
    <span class="metric-chip ${d.valid ? "chip-ok" : "chip-bad"}">${d.valid ? "PASS" : "FAULT"}</span>
    <span class="metric-chip">Ratio <strong>${ratio}</strong></span>
    <span class="metric-chip">Reaction <strong>${k.reaction_torque_nm.toFixed(1)} N·m</strong></span>
    <span class="metric-chip">Slip Heat <strong>${k.total_slip_heat_watts.toFixed(0)} W</strong></span>
    <span class="metric-chip">Parts <strong>${d.model.parts.length}</strong></span>
    <span class="metric-chip">Time <strong>${d.physics.latency_us + d.spatial.latency_us} µs</strong></span>
  `;
  const allV = [
    ...d.physics.violations.map((v) => ({ kind: "PHYS", ...v })),
    ...d.spatial.violations.map((v) => ({ kind: "SPAT", ...v })),
  ];
  const el = document.getElementById("violations-out");
  el.innerHTML = allV.length
    ? allV.map((v) => `<div class="item ${v.severity === "fatal" ? "err" : "warn"}"><strong>[${escHtml(v.kind)}] ${escHtml(v.code)}</strong>: ${escHtml(v.message)}</div>`).join("")
    : `<div class="badge-ok">All 8 physics rules &amp; 3D spatial checks passed.</div>`;
}

// ------------------------- Interactive Legend -------------------------
function renderLegend(d) {
  const bar = document.getElementById("legend-bar");
  const sub = document.getElementById("legend-sub");
  if (!bar || !d) return;
  let items = [];
  if (d.kind === "model" && d.scene) {
    sub.textContent = `${d.scene.parts.length} parts · hover to highlight in viewport`;
    items = d.scene.parts.map((p) => {
      const bad = isBadSeverity(p.violation_severity);
      const rpm = Math.abs(p.omega_rad_s) > 0.05 ? `${(p.omega_rad_s * 9.5493).toFixed(0)} RPM` : "static / fixed";
      return {
        id: p.part_id,
        name: p.name,
        val: `${p.archetype_id.replace(/_/g, " ")} · ${rpm}`,
        color: bad ? "#f43f5e" : p.color_hex,
        badge: bad ? "fault" : "ok",
      };
    });
  } else if (d.kind === "univ" && d.graph && d.trace) {
    const unit = inferUnit(d.graph);
    const badNodes = new Set();
    for (const v of [...d.trace.scap.violations, ...d.trace.exergy.violations]) {
      if (isBadSeverity(v.severity)) for (const nid of v.nodes || []) badNodes.add(nid);
    }
    const clampedSet = new Set();
    for (const s of d.trace.snapshots || []) for (const c of s.clamped_nodes || []) clampedSet.add(c);

    if (d.graph.spatial_layers && d.graph.spatial_layers.length) {
      sub.textContent = `${d.graph.spatial_layers.length} thermal layers · ${unit} · hover to highlight`;
      items = d.graph.spatial_layers.map((l, i) => {
        const pk = d.trace.peak_efforts[l.node_id];
        const fn = d.trace.final_efforts[l.node_id];
        const clamped = clampedSet.has(l.node_id);
        const bad = badNodes.has(l.node_id);
        return {
          id: l.node_id,
          name: l.label,
          val: `peak ${pk != null ? pk.toFixed(1) : "—"}${unit} · end ${fn != null ? fn.toFixed(1) : "—"}${unit}`,
          color: CURVE_COLORS[i % CURVE_COLORS.length],
          badge: bad ? "fault" : clamped ? "clamp" : "ok",
        };
      });
    } else {
      sub.textContent = `${d.graph.nodes.length} Bond-Graph nodes · hover to highlight`;
      items = d.graph.nodes
        .filter((n) => n.kind?.kind !== "threshold_sensor")
        .slice(0, 12)
        .map((n) => {
          const kn = n.kind?.kind || "";
          const bad = badNodes.has(n.id);
          const col =
            kn === "effort_source" || kn === "flow_source" ? "#38bdf8" :
            kn === "compliance" ? "#fb923c" :
            kn === "inertia" ? "#a78bfa" :
            kn === "resistor" ? "#fbbf24" :
            kn === "threshold_clamp" ? "#22d3ee" :
            kn === "ground" ? "#34d399" :
            kn === "gyrator" ? "#f472b6" :
            kn === "transformer" ? "#2dd4bf" : "#94a3b8";
          const pk = d.trace.peak_efforts[n.id];
          return {
            id: n.id,
            name: n.name || n.id,
            val: `${kn.replace(/_/g, " ")}${pk != null ? ` · ${pk.toFixed(1)}${unit}` : ""}`,
            color: bad ? "#f43f5e" : col,
            badge: bad ? "fault" : "ok",
          };
        });
    }
  }

  bar.innerHTML = items
    .map(
      (it) => `
      <div class="legend-item ${it.badge === "fault" ? "is-fault" : ""} ${hoveredId === it.id ? "is-hi" : ""}" data-id="${escHtml(it.id)}">
        <span class="legend-swatch" style="background:${escHtml(it.color)}"></span>
        <div class="legend-meta">
          <span class="legend-name" title="${escHtml(it.name)}">${escHtml(it.name)}</span>
          <span class="legend-val">${escHtml(it.val)}</span>
        </div>
        <span class="legend-badge ${it.badge}">${it.badge}</span>
      </div>`
    )
    .join("");

  bar.querySelectorAll(".legend-item").forEach((el) => {
    el.addEventListener("mouseenter", () => setHighlight(el.dataset.id));
    el.addEventListener("mouseleave", () => setHighlight(null));
  });
}

// ------------------------- Viewport Dispatcher -------------------------
function disposeThree() {
  if (threeCtx) {
    if (threeCtx.raf) cancelAnimationFrame(threeCtx.raf);
    if (threeCtx.cleanup) threeCtx.cleanup();
    threeCtx = null;
  }
}

async function updateViewport() {
  if (!currentData) return;
  updateStageTitle(currentData);
  updateExportLink();
  const c2d = document.getElementById("view-2d");
  const c3d = document.getElementById("three-canvas");
  if (currentMode === "3d" && window.THREE) {
    c2d.classList.add("hidden");
    c3d.classList.remove("hidden");
    if (currentData.kind === "univ") {
      renderThreeBondGraph(c3d, currentData.graph, currentData.trace);
    } else {
      renderThreeScene(c3d, currentData.scene);
    }
  } else {
    disposeThree();
    c3d.classList.add("hidden");
    c2d.classList.remove("hidden");
    render2DView();
  }
}

// ------------------------- Procedural Three.js CAD Engine -------------------------
function makeExternalGearShape(rPitch, rInner, teeth, cutaway = false) {
  const n = Math.max(8, Math.min(60, teeth || 24));
  const toothH = Math.max(1.8, Math.min(5.2, (Math.PI * rPitch) / (n * 1.4)));
  const rRoot = Math.max(rInner + 2.0, rPitch - toothH * 0.55);
  const rTip = rPitch + toothH * 0.48;
  const maxAng = cutaway ? Math.PI * 1.45 : Math.PI * 2;
  const steps = cutaway ? Math.round(n * 0.725) : n;
  const dA = (Math.PI * 2) / n;

  const shape = new THREE.Shape();
  for (let i = 0; i < steps; i++) {
    const a0 = i * dA;
    const a1 = a0 + dA * 0.16;
    const a2 = a0 + dA * 0.30;
    const a3 = a0 + dA * 0.54;
    const a4 = a0 + dA * 0.68;
    const pts = [
      [rRoot, a0], [rRoot, a1], [rTip, a2], [rTip, a3], [rRoot, a4],
    ];
    for (let j = 0; j < pts.length; j++) {
      const [rr, aa] = pts[j];
      const x = Math.cos(aa) * rr;
      const y = Math.sin(aa) * rr;
      if (i === 0 && j === 0) shape.moveTo(x, y);
      else shape.lineTo(x, y);
    }
  }
  if (cutaway) {
    shape.lineTo(Math.cos(maxAng) * rInner, Math.sin(maxAng) * rInner);
    for (let k = 28; k >= 0; k--) {
      const aa = (k / 28) * maxAng;
      shape.lineTo(Math.cos(aa) * rInner, Math.sin(aa) * rInner);
    }
    shape.closePath();
  } else {
    shape.closePath();
    if (rInner > 0.5) {
      const hole = new THREE.Path();
      hole.absarc(0, 0, rInner, 0, Math.PI * 2, true);
      shape.holes.push(hole);
    }
  }
  return shape;
}

function makeInternalRingShape(rOuter, rInner, teeth) {
  // 260-degree CAD cutaway ring with inward-facing teeth so the sun & planets shine inside!
  const maxAng = Math.PI * 1.44;
  const n = Math.max(16, Math.min(64, teeth || 48));
  const steps = Math.round(n * 0.72);
  const toothH = Math.max(1.8, Math.min(4.6, (Math.PI * rInner) / (n * 1.35)));
  const rRoot = rInner + toothH * 0.5;
  const rTip = Math.max(6, rInner - toothH * 0.5);
  const dA = (Math.PI * 2) / n;

  const shape = new THREE.Shape();
  for (let k = 0; k <= 36; k++) {
    const a = (k / 36) * maxAng;
    const x = Math.cos(a) * rOuter;
    const y = Math.sin(a) * rOuter;
    if (k === 0) shape.moveTo(x, y);
    else shape.lineTo(x, y);
  }
  for (let i = steps - 1; i >= 0; i--) {
    const a0 = i * dA;
    const pts = [
      [rRoot, a0 + dA * 0.68], [rTip, a0 + dA * 0.54], [rTip, a0 + dA * 0.30], [rRoot, a0 + dA * 0.16],
    ];
    for (const [rr, aa] of pts) {
      if (aa <= maxAng) shape.lineTo(Math.cos(aa) * rr, Math.sin(aa) * rr);
    }
  }
  shape.closePath();
  return shape;
}

function makeHollowArcShape(rOuter, rInner, maxAng = Math.PI * 1.45) {
  const shape = new THREE.Shape();
  const segs = 36;
  for (let k = 0; k <= segs; k++) {
    const a = (k / segs) * maxAng;
    const x = Math.cos(a) * rOuter;
    const y = Math.sin(a) * rOuter;
    if (k === 0) shape.moveTo(x, y);
    else shape.lineTo(x, y);
  }
  if (rInner > 0.5) {
    for (let k = segs; k >= 0; k--) {
      const a = (k / segs) * maxAng;
      shape.lineTo(Math.cos(a) * rInner, Math.sin(a) * rInner);
    }
  } else {
    shape.lineTo(0, 0);
  }
  shape.closePath();
  return shape;
}

function extrudeAlongX(shape, length, bevel = 0.6) {
  const geo = new THREE.ExtrudeGeometry(shape, {
    depth: Math.max(1.5, length - bevel * 2),
    bevelEnabled: bevel > 0,
    bevelThickness: bevel,
    bevelSize: bevel * 0.6,
    bevelSegments: 2,
    curveSegments: 28,
  });
  geo.translate(0, 0, -(length - bevel * 2) * 0.5);
  geo.rotateY(Math.PI / 2);
  return geo;
}

function fallbackTo2D() {
  const c2d = document.getElementById("view-2d");
  const c3d = document.getElementById("three-canvas");
  if (!c2d || !c3d || !currentData) return;
  disposeThree();
  c3d.classList.add("hidden");
  c2d.classList.remove("hidden");
  const { ctx, w, h } = prepCanvas2D(c2d);
  hitBoxes2D = [];
  chartScrub = null;
  if (currentData.kind === "univ") {
    render2DBondGraph(ctx, w, h, currentData.graph, currentData.trace);
  } else {
    render2DIsometric(ctx, w, h, currentData.scene);
  }
  const hint = document.getElementById("stage-hint");
  if (hint) hint.textContent = "WebGL unavailable in this tab — showing 2D Isometric fallback";
}

function getOrCreateRenderer(canvas) {
  if (!sharedCanvasWired) {
    canvas.addEventListener("webglcontextlost", (e) => {
      e.preventDefault();
      console.warn("WebGL context lost — switching to 2D fallback.");
      disposeThree();
      sharedRenderer = null;
      if (currentMode === "3d") fallbackTo2D();
    });
    canvas.addEventListener("webglcontextrestored", () => {
      console.info("WebGL context restored.");
      if (currentMode === "3d") updateViewport();
    });
    sharedCanvasWired = true;
  }
  if (sharedRenderer && sharedRenderer.getContext && !sharedRenderer.getContext().isContextLost()) {
    return sharedRenderer;
  }
  try {
    sharedRenderer = new THREE.WebGLRenderer({
      canvas,
      antialias: true,
      alpha: false,
      powerPreference: "low-power",
      preserveDrawingBuffer: false,
    });
    return sharedRenderer;
  } catch (err) {
    console.warn("WebGL unavailable:", err);
    sharedRenderer = null;
    return null;
  }
}

function setupStudioScene(canvas, camDist) {
  disposeThree();
  const renderer = getOrCreateRenderer(canvas);
  if (!renderer) return null;
  const dpr = Math.min(window.devicePixelRatio || 1, 1.25);
  const w = canvas.clientWidth || 760;
  const h = canvas.clientHeight || 440;
  renderer.setPixelRatio(dpr);
  renderer.setSize(w, h, false);

  const scene = new THREE.Scene();
  scene.background = new THREE.Color(0x091020);
  scene.fog = new THREE.Fog(0x091020, camDist * 2.1, camDist * 4.5);

  const camera = new THREE.PerspectiveCamera(40, w / h, 1, 6000);

  // Studio 3-point lighting
  scene.add(new THREE.HemisphereLight(0xdbeafe, 0x1e293b, 0.95));
  const key = new THREE.DirectionalLight(0xffffff, 1.15);
  key.position.set(240, 320, 260);
  scene.add(key);
  const rim = new THREE.DirectionalLight(0x38bdf8, 0.55);
  rim.position.set(-260, 140, -240);
  scene.add(rim);
  const fill = new THREE.DirectionalLight(0xfbbf24, 0.25);
  fill.position.set(0, -180, 180);
  scene.add(fill);

  // Subtle floor grid & XYZ axes triad
  const grid = new THREE.GridHelper(Math.max(400, camDist * 1.4), 16, 0x334155, 0x172235);
  grid.position.y = -camDist * 0.30;
  scene.add(grid);
  const axes = new THREE.AxesHelper(camDist * 0.14);
  axes.position.set(-camDist * 0.36, -camDist * 0.28, -camDist * 0.22);
  scene.add(axes);

  // Interactive mouse orbit + wheel zoom
  const onDown = (e) => {
    camState.dragging = true;
    camState.autoOrbit = false;
    camState.lastX = e.clientX;
    camState.lastY = e.clientY;
  };
  const onMoveOrbit = (e) => {
    if (!camState.dragging) return;
    const dx = e.clientX - camState.lastX;
    const dy = e.clientY - camState.lastY;
    camState.lastX = e.clientX;
    camState.lastY = e.clientY;
    camState.azim -= dx * 0.008;
    camState.elev = Math.max(-1.1, Math.min(1.25, camState.elev + dy * 0.007));
  };
  const onUp = () => { camState.dragging = false; };
  const onWheel = (e) => {
    e.preventDefault();
    camState.zoom = Math.max(0.45, Math.min(2.4, camState.zoom * (e.deltaY > 0 ? 1.09 : 0.92)));
  };
  canvas.addEventListener("mousedown", onDown);
  window.addEventListener("mousemove", onMoveOrbit);
  window.addEventListener("mouseup", onUp);
  canvas.addEventListener("wheel", onWheel, { passive: false });

  const cleanupBase = () => {
    canvas.removeEventListener("mousedown", onDown);
    window.removeEventListener("mousemove", onMoveOrbit);
    window.removeEventListener("mouseup", onUp);
    canvas.removeEventListener("wheel", onWheel);
    // Dispose scene children only — keep sharedRenderer alive across switches to avoid WebGL context loss!
    scene.traverse((obj) => {
      if (obj.geometry && typeof obj.geometry.dispose === "function") obj.geometry.dispose();
      if (obj.material) {
        const mats = Array.isArray(obj.material) ? obj.material : [obj.material];
        for (const m of mats) {
          if (m && typeof m.dispose === "function") m.dispose();
        }
      }
    });
    if (typeof scene.clear === "function") scene.clear();
  };

  return { renderer, scene, camera, cleanupBase };
}

function attachRaycasterHover(canvas, camera, pickables, onPick) {
  const raycaster = new THREE.Raycaster();
  const mouse = new THREE.Vector2();
  const onMove = (e) => {
    if (camState.dragging) {
      showTooltip(0, 0, null);
      return;
    }
    const rect = canvas.getBoundingClientRect();
    mouse.x = ((e.clientX - rect.left) / rect.width) * 2 - 1;
    mouse.y = -((e.clientY - rect.top) / rect.height) * 2 + 1;
    raycaster.setFromCamera(mouse, camera);
    const hits = raycaster.intersectObjects(pickables, true);
    if (hits.length) {
      let obj = hits[0].object;
      while (obj && !obj.userData.partMeta && obj.parent) obj = obj.parent;
      if (obj && obj.userData.partMeta) {
        onPick(obj.userData.partMeta, e.clientX - rect.left, e.clientY - rect.top);
        return;
      }
    }
    onPick(null, 0, 0);
  };
  const onLeave = () => onPick(null, 0, 0);
  canvas.addEventListener("mousemove", onMove);
  canvas.addEventListener("mouseleave", onLeave);
  return () => {
    canvas.removeEventListener("mousemove", onMove);
    canvas.removeEventListener("mouseleave", onLeave);
  };
}

function renderThreeScene(canvas, sceneData) {
  const camDist = sceneData.camera_distance || 440;
  const studio = setupStudioScene(canvas, camDist);
  if (!studio) { fallbackTo2D(); return; }
  const { renderer, scene, camera, cleanupBase } = studio;

  const spinners = [];
  const planetSpinners = [];
  const pickables = [];
  const matsByPart = new Map();

  for (const p of sceneData.parts) {
    const prim = p.primitive;
    const c = prim.center || { x: 0, y: 0, z: 0 };
    const isBad = isBadSeverity(p.violation_severity);
    const baseColor = isBad ? new THREE.Color(0xf43f5e) : new THREE.Color(p.color_hex);

    const group = new THREE.Group();
    group.position.set(c.x, c.y, c.z);
    group.userData.partMeta = {
      id: p.part_id,
      name: p.name,
      arch: p.archetype_id,
      omega: p.omega_rad_s,
      bad: isBad,
      sev: p.violation_severity || "ok",
    };

    const partMats = [];
    const regMat = (m) => { partMats.push(m); return m; };

    if (p.is_housing) {
      // Translucent brushed aluminum 215-deg cutaway shell + end flanges
      const rOut = prim.outer_radius_mm || 130;
      const rIn = prim.inner_radius_mm || rOut - 12;
      const len = prim.length_mm || 300;
      const shellGeo = extrudeAlongX(makeHollowArcShape(rOut, rIn, Math.PI * 1.18), len, 0);
      // Rotate so open window faces camera (+Z / +Y)
      shellGeo.rotateX(Math.PI * 0.62);
      const m = regMat(new THREE.MeshStandardMaterial({
        color: isBad ? 0xf43f5e : 0x64748b,
        metalness: 0.55,
        roughness: 0.42,
        transparent: true,
        opacity: isBad ? 0.42 : 0.34,
      }));
      const mesh = new THREE.Mesh(shellGeo, m);
      group.add(mesh);
      const edges = new THREE.LineSegments(
        new THREE.EdgesGeometry(shellGeo, 28),
        new THREE.LineBasicMaterial({ color: isBad ? 0xfda4af : 0x94a3b8, transparent: true, opacity: 0.42 })
      );
      group.add(edges);
    } else if (prim.shape === "gear_disc" && prim.internal) {
      // Internal ring gear — 260-deg cutaway with inward teeth!
      const rIn = prim.inner_radius_mm || 64;
      const rOut = prim.pitch_radius_mm || rIn + 16;
      const geo = extrudeAlongX(makeInternalRingShape(rOut, rIn, prim.teeth || 48), prim.length_mm || 38, 0.7);
      geo.rotateX(Math.PI * 0.52);
      const m = regMat(new THREE.MeshStandardMaterial({
        color: baseColor, metalness: 0.72, roughness: 0.28,
        emissive: isBad ? 0x6b0f22 : 0x000000, emissiveIntensity: isBad ? 0.55 : 0,
      }));
      group.add(new THREE.Mesh(geo, m));
      group.add(new THREE.LineSegments(new THREE.EdgesGeometry(geo, 30), new THREE.LineBasicMaterial({ color: 0x0f172a, transparent: true, opacity: 0.35 })));
    } else if (prim.shape === "gear_disc") {
      // External toothed spur/sun gear!
      const geo = extrudeAlongX(makeExternalGearShape(prim.pitch_radius_mm || 32, prim.inner_radius_mm || 14, prim.teeth || 24, false), prim.length_mm || 34, 0.6);
      const m = regMat(new THREE.MeshStandardMaterial({
        color: baseColor, metalness: 0.76, roughness: 0.24,
        emissive: isBad ? 0x6b0f22 : 0x000000, emissiveIntensity: isBad ? 0.55 : 0,
      }));
      group.add(new THREE.Mesh(geo, m));
    } else if (p.archetype_id === "planetary_gearset") {
      // Open carrier flange + 3 meshing orbiting planet pinion gears!
      const rIn = prim.inner_radius_mm || 34;
      const rOut = prim.outer_radius_mm || 62;
      const len = prim.length_mm || 34;
      const rOrbit = (rIn + rOut) * 0.52;
      const rPinion = Math.max(8, (rOut - rIn) * 0.44);
      const cageMat = regMat(new THREE.MeshStandardMaterial({
        color: baseColor, metalness: 0.65, roughness: 0.35, transparent: true, opacity: 0.62,
        emissive: isBad ? 0x6b0f22 : 0x000000, emissiveIntensity: isBad ? 0.5 : 0,
      }));
      const ringGeo = extrudeAlongX(makeHollowArcShape(rOrbit + 5, rOrbit - 5, Math.PI * 2), 4.5, 0.3);
      const frontRing = new THREE.Mesh(ringGeo, cageMat);
      frontRing.position.x = len * 0.44;
      const backRing = new THREE.Mesh(ringGeo, cageMat);
      backRing.position.x = -len * 0.44;
      group.add(frontRing, backRing);

      const pinGeo = extrudeAlongX(makeExternalGearShape(rPinion, rPinion * 0.35, 14, false), len * 0.76, 0.4);
      const pinMat = regMat(new THREE.MeshStandardMaterial({
        color: isBad ? 0xfb7185 : 0x7dd3fc, metalness: 0.82, roughness: 0.2,
      }));
      for (let i = 0; i < 3; i++) {
        const ang = (i / 3) * Math.PI * 2;
        const pMesh = new THREE.Mesh(pinGeo, pinMat);
        pMesh.position.set(0, Math.cos(ang) * rOrbit, Math.sin(ang) * rOrbit);
        group.add(pMesh);
        planetSpinners.push({ mesh: pMesh, omega: (p.omega_rad_s || 0) * -2.1 });
        // Pin shaft
        const pinShaft = new THREE.Mesh(
          new THREE.CylinderGeometry(rPinion * 0.3, rPinion * 0.3, len * 0.96, 12).rotateZ(Math.PI / 2),
          regMat(new THREE.MeshStandardMaterial({ color: 0xe2e8f0, metalness: 0.88, roughness: 0.2 }))
        );
        pinShaft.position.copy(pMesh.position);
        group.add(pinShaft);
      }
    } else if (p.archetype_id === "rolling_bearing" || p.archetype_id === "journal_bearing") {
      // Inner race + outer race + 10 gleaming chrome balls!
      const rOut = prim.outer_radius_mm || 34;
      const rIn = prim.inner_radius_mm || 14.5;
      const len = prim.length_mm || 18;
      const rMid = (rOut + rIn) * 0.5;
      const ballR = Math.max(2.2, (rOut - rIn) * 0.28);
      const raceMat = regMat(new THREE.MeshStandardMaterial({
        color: isBad ? 0xf43f5e : 0x3b82f6, metalness: 0.72, roughness: 0.28,
      }));
      const outerGeo = extrudeAlongX(makeHollowArcShape(rOut, rMid + ballR * 0.72, Math.PI * 2), len, 0.35);
      const innerGeo = extrudeAlongX(makeHollowArcShape(rMid - ballR * 0.72, rIn, Math.PI * 2), len, 0.35);
      group.add(new THREE.Mesh(outerGeo, raceMat), new THREE.Mesh(innerGeo, raceMat));
      const ballGeo = new THREE.SphereGeometry(ballR, 14, 12);
      const ballMat = regMat(new THREE.MeshStandardMaterial({ color: 0xf1f5f9, metalness: 0.95, roughness: 0.08 }));
      for (let i = 0; i < 10; i++) {
        const a = (i / 10) * Math.PI * 2;
        const b = new THREE.Mesh(ballGeo, ballMat);
        b.position.set(0, Math.cos(a) * rMid, Math.sin(a) * rMid);
        group.add(b);
      }
    } else if (prim.shape === "disc_stack") {
      // Alternating bronze friction & bright-steel hollow clutch plates (260° cutaway)
      const rOut = prim.outer_radius_mm || 74;
      const rIn = prim.inner_radius_mm || 36;
      const len = prim.length_mm || 36;
      const count = Math.max(4, Math.min(10, prim.plate_count || 8));
      const discGeo = extrudeAlongX(makeHollowArcShape(rOut, rIn, Math.PI * 1.48), len / (count * 1.35), 0.15);
      discGeo.rotateX(Math.PI * 0.52);
      const mSteel = regMat(new THREE.MeshStandardMaterial({ color: isBad ? 0xf43f5e : 0xe2e8f0, metalness: 0.85, roughness: 0.22 }));
      const mFriction = regMat(new THREE.MeshStandardMaterial({ color: isBad ? 0xbe123c : 0xd97706, metalness: 0.3, roughness: 0.65 }));
      for (let i = 0; i < count; i++) {
        const d = new THREE.Mesh(discGeo, i % 2 === 0 ? mFriction : mSteel);
        d.position.x = -len * 0.45 + (i / (count - 1)) * len * 0.9;
        group.add(d);
      }
    } else if (p.archetype_id === "brake_band") {
      // Open C-clamp reaction brake band with twin apply lugs
      const rOut = prim.outer_radius_mm || 96;
      const rIn = prim.inner_radius_mm || 84;
      const len = prim.length_mm || 34;
      const bandGeo = extrudeAlongX(makeHollowArcShape(rOut, rIn, Math.PI * 1.72), len, 0.4);
      bandGeo.rotateX(Math.PI * 0.15);
      const m = regMat(new THREE.MeshStandardMaterial({
        color: isBad ? 0xf43f5e : 0xfb7185, metalness: 0.55, roughness: 0.4,
        emissive: isBad ? 0x881337 : 0x000000, emissiveIntensity: isBad ? 0.6 : 0,
      }));
      group.add(new THREE.Mesh(bandGeo, m));
    } else if (prim.shape === "box3_d") {
      // Finned heat-exchanger / cooler block
      const m = regMat(new THREE.MeshStandardMaterial({ color: baseColor, metalness: 0.62, roughness: 0.35 }));
      const core = new THREE.Mesh(new THREE.BoxGeometry(prim.size_x, prim.size_y, prim.size_z), m);
      group.add(core);
      for (let i = -3; i <= 3; i++) {
        const fin = new THREE.Mesh(
          new THREE.BoxGeometry(prim.size_x * 0.92, prim.size_y * 1.25, 1.4),
          regMat(new THREE.MeshStandardMaterial({ color: 0x5eead4, metalness: 0.8, roughness: 0.25 }))
        );
        fin.position.z = (i / 3.5) * prim.size_z * 0.48;
        group.add(fin);
      }
    } else if (p.archetype_id === "rotating_shaft") {
      // Machined shaft with subtle dark spline strips so rotation is clearly visible!
      const r = prim.radius_mm || 14;
      const len = prim.length_mm || 140;
      const sGeo = new THREE.CylinderGeometry(r, r, len, 24).rotateZ(Math.PI / 2);
      const m = regMat(new THREE.MeshStandardMaterial({ color: isBad ? 0xf43f5e : 0xcbd5e1, metalness: 0.88, roughness: 0.2 }));
      group.add(new THREE.Mesh(sGeo, m));
      const stripeGeo = new THREE.BoxGeometry(len * 0.96, r * 0.2, r * 0.22);
      const stripeMat = regMat(new THREE.MeshStandardMaterial({ color: 0x334155, metalness: 0.5, roughness: 0.6 }));
      for (let i = 0; i < 4; i++) {
        const a = (i / 4) * Math.PI * 2;
        const st = new THREE.Mesh(stripeGeo, stripeMat);
        st.position.set(0, Math.cos(a) * r * 0.96, Math.sin(a) * r * 0.96);
        group.add(st);
      }
    } else {
      const rOut = prim.outer_radius_mm || prim.radius_mm || 20;
      const rIn = prim.inner_radius_mm || 0;
      const len = prim.length_mm || 24;
      const geo = rIn > 0.5
        ? extrudeAlongX(makeHollowArcShape(rOut, rIn, Math.PI * 1.6), len, 0.3)
        : new THREE.CylinderGeometry(rOut, rOut, len, 24).rotateZ(Math.PI / 2);
      const m = regMat(new THREE.MeshStandardMaterial({ color: baseColor, metalness: 0.68, roughness: 0.3 }));
      group.add(new THREE.Mesh(geo, m));
    }

    matsByPart.set(p.part_id, partMats);
    pickables.push(group);
    scene.add(group);
    if (!p.is_housing && Math.abs(p.omega_rad_s) > 0.01) {
      spinners.push({ obj: group, omega: p.omega_rad_s });
    }
  }

  const updateHighlight = (hid) => {
    for (const [pid, mats] of matsByPart.entries()) {
      const active = !!hid && pid === hid;
      for (const m of mats) {
        if (!m.emissive) continue;
        if (active) {
          m.emissive.setHex(0x38bdf8);
          m.emissiveIntensity = 0.72;
        } else {
          const isBad = isBadSeverity(sceneData.parts.find((x) => x.part_id === pid)?.violation_severity);
          m.emissive.setHex(isBad ? 0x6b0f22 : 0x000000);
          m.emissiveIntensity = isBad ? 0.5 : 0;
        }
      }
    }
  };

  const detachRay = attachRaycasterHover(canvas, camera, pickables, (meta, mx, my) => {
    if (!meta) {
      setHighlight(null);
      showTooltip(0, 0, null);
      return;
    }
    setHighlight(meta.id);
    const rpm = Math.abs(meta.omega) > 0.05 ? `${(meta.omega * 9.5493).toFixed(0)} RPM (${meta.omega.toFixed(1)} rad/s)` : "stationary";
    showTooltip(
      mx, my,
      `<strong>${escHtml(meta.name)}</strong><div class="tt-sub">${escHtml(meta.arch.replace(/_/g, " "))}</div>` +
      `<div>Spin: ${rpm}</div>` +
      `<div class="${meta.bad ? "tt-bad" : "tt-ok"}">Status: ${escHtml(meta.sev.toUpperCase())}</div>`
    );
  });

  let lastFrame = 0;
  function tick(now) {
    threeCtx.raf = requestAnimationFrame(tick);
    if (document.hidden) return;
    if (now - lastFrame < 38) return;
    lastFrame = now;
    if (camState.autoOrbit && !camState.dragging) camState.azim += 0.0038;
    const d = camDist * camState.zoom;
    camera.position.set(
      Math.sin(camState.azim) * Math.cos(camState.elev) * d,
      Math.sin(camState.elev) * d,
      Math.cos(camState.azim) * Math.cos(camState.elev) * d
    );
    camera.lookAt(0, 0, 0);
    for (const s of spinners) s.obj.rotation.x += s.omega * 0.00055;
    for (const ps of planetSpinners) ps.mesh.rotation.x += ps.omega * 0.00055;
    renderer.render(scene, camera);
  }
  threeCtx = {
    raf: 0,
    updateHighlight,
    renderOnce: () => renderer.render(scene, camera),
    cleanup: () => { detachRay(); cleanupBase(); },
  };
  threeCtx.raf = requestAnimationFrame(tick);
  if (hoveredId) updateHighlight(hoveredId);
}

// 3D Thermal Slab Stack (Steak, Rocket Nozzle, EV Battery, Steel) or 3D BondGraph network
function renderThreeBondGraph(canvas, graph, trace) {
  const camDist = 360;
  const studio = setupStudioScene(canvas, camDist);
  if (!studio) { fallbackTo2D(); return; }
  const { renderer, scene, camera, cleanupBase } = studio;
  const pickables = [];
  const matsById = new Map();
  const steamPuffs = [];
  const unit = inferUnit(graph);

  if (graph.spatial_layers && graph.spatial_layers.length) {
    const snapIdx = Math.min(trace.snapshots.length - 1, Math.floor(trace.snapshots.length * 0.45));
    const snap = trace.snapshots[snapIdx];
    const totalH = 116;
    const sumThick = graph.spatial_layers.reduce((a, l) => a + l.thickness_mm, 0) || 1;
    // Reverse so skillet rests on the floor at bottom, crust above it, outer band, and core on top.
    const layersBottomUp = [...graph.spatial_layers].reverse();
    let curY = -totalH * 0.55;
    for (const l of layersBottomUp) {
      const lh = Math.max(16, (l.thickness_mm / sumThick) * totalH);
      const lw = Math.max(120, l.width_mm);
      const temp = snap?.efforts?.[l.node_id] ?? trace.peak_efforts[l.node_id] ?? 22;
      const clamped = !!snap?.clamped_nodes?.includes(l.node_id);
      const col = new THREE.Color(thermalHex(temp, clamped));
      const baseEmHex = clamped ? 0x0e7490 : temp > 170 ? 0x7c2d12 : 0x000000;
      const baseEmInt = clamped ? 0.5 : temp > 170 ? 0.35 : 0;
      const mat = new THREE.MeshStandardMaterial({
        color: col,
        metalness: l.node_id === "skillet" ? 0.8 : 0.15,
        roughness: l.node_id === "skillet" ? 0.3 : 0.72,
        emissive: baseEmHex,
        emissiveIntensity: baseEmInt,
      });
      mat.userData = { baseEmHex, baseEmInt };
      const mesh = new THREE.Mesh(new THREE.BoxGeometry(lw, lh, lw * 0.68), mat);
      mesh.position.set(0, curY + lh * 0.5, 0);
      mesh.userData.partMeta = {
        id: l.node_id, name: l.label, arch: clamped ? "clamped thermal layer (100°C)" : "thermal layer",
        val: `${temp.toFixed(1)} ${unit}`, bad: false, sev: clamped ? "CLAMP" : "OK",
      };
      scene.add(mesh);
      pickables.push(mesh);
      matsById.set(l.node_id, [mat]);

      if (clamped) {
        const puffGeo = new THREE.SphereGeometry(8.5, 10, 8);
        const puffMat = new THREE.MeshBasicMaterial({ color: 0x67e8f9, transparent: true, opacity: 0.62 });
        const topOfStack = curY + totalH;
        for (let i = 0; i < 20; i++) {
          const s = new THREE.Mesh(puffGeo, puffMat);
          const edgeAng = (i / 20) * Math.PI * 2;
          const rx = lw * 0.54;
          const rz = lw * 0.38;
          const baseY = curY + lh + 4;
          const startX = Math.cos(edgeAng) * rx;
          const startZ = Math.sin(edgeAng) * rz;
          s.position.set(startX, baseY + Math.random() * (topOfStack - baseY + 55), startZ);
          s.userData = { baseY, maxH: (topOfStack - baseY) + 72, baseX: startX, baseZ: startZ, speed: 0.65 + Math.random() * 0.55, phase: Math.random() * Math.PI * 2 };
          scene.add(s);
          steamPuffs.push(s);
        }
      }
      curY += lh + 2.5;
    }
  } else {
    // Generic 3D Bond-Graph network
    const n = Math.max(1, graph.nodes.length);
    const rad = 115;
    const posMap = new Map();
    const badNodes = new Set();
    for (const v of [...trace.scap.violations, ...trace.exergy.violations]) {
      if (isBadSeverity(v.severity)) for (const nid of v.nodes || []) badNodes.add(nid);
    }
    graph.nodes.forEach((node, i) => {
      const ang = (i / n) * Math.PI * 2;
      const p = new THREE.Vector3(Math.cos(ang) * rad, Math.sin(ang * 2) * 28, Math.sin(ang) * rad);
      posMap.set(node.id, p);
      const bad = badNodes.has(node.id);
      const kn = node.kind?.kind || "";
      const col = bad ? 0xf43f5e : kn === "compliance" ? 0xfb923c : kn === "inertia" ? 0xa78bfa : kn === "resistor" ? 0xfbbf24 : kn === "ground" ? 0x34d399 : 0x38bdf8;
      const mat = new THREE.MeshStandardMaterial({ color: col, metalness: 0.4, roughness: 0.35, emissive: bad ? 0x881337 : 0x000000, emissiveIntensity: bad ? 0.6 : 0 });
      const mesh = new THREE.Mesh(new THREE.SphereGeometry(14, 18, 14), mat);
      mesh.position.copy(p);
      const pk = trace.peak_efforts[node.id];
      mesh.userData.partMeta = {
        id: node.id, name: node.name || node.id, arch: kn,
        val: pk != null ? `peak ${pk.toFixed(1)} ${unit}` : "", bad, sev: bad ? "FAULT" : "OK",
      };
      scene.add(mesh);
      pickables.push(mesh);
      matsById.set(node.id, [mat]);
    });
    for (const b of graph.bonds) {
      const p0 = posMap.get(b.from_node);
      const p1 = posMap.get(b.to_node);
      if (p0 && p1) {
        const conflict = trace.scap.bond_causality?.[b.id] === "conflict";
        const g = new THREE.BufferGeometry().setFromPoints([p0, p1]);
        scene.add(new THREE.Line(g, new THREE.LineBasicMaterial({ color: conflict ? 0xf43f5e : 0x64748b })));
      }
    }
  }

  const updateHighlight = (hid) => {
    for (const [id, mats] of matsById.entries()) {
      for (const m of mats) {
        if (!m.emissive) continue;
        if (hid && id === hid) {
          m.emissive.setHex(0x38bdf8);
          m.emissiveIntensity = 0.7;
        } else if (m.userData && m.userData.baseEmHex !== undefined) {
          m.emissive.setHex(m.userData.baseEmHex);
          m.emissiveIntensity = m.userData.baseEmInt;
        } else {
          m.emissiveIntensity = m.emissive.getHex() === 0x38bdf8 ? 0 : 0.35;
        }
      }
    }
  };

  const detachRay = attachRaycasterHover(canvas, camera, pickables, (meta, mx, my) => {
    if (!meta) { setHighlight(null); showTooltip(0, 0, null); return; }
    setHighlight(meta.id);
    const cls = meta.bad ? "tt-bad" : meta.sev === "CLAMP" ? "tt-warn" : "tt-ok";
    showTooltip(mx, my, `<strong>${escHtml(meta.name)}</strong><div class="tt-sub">${escHtml(meta.arch)}</div><div>${escHtml(meta.val)}</div><div class="${cls}">${escHtml(meta.sev)}</div>`);
  });

  let lastFrame = 0;
  function tick(now) {
    threeCtx.raf = requestAnimationFrame(tick);
    if (document.hidden) return;
    if (now - lastFrame < 38) return;
    lastFrame = now;
    if (camState.autoOrbit && !camState.dragging) camState.azim += 0.003;
    const d = camDist * camState.zoom;
    camera.position.set(
      Math.sin(camState.azim) * Math.cos(camState.elev) * d,
      Math.sin(camState.elev) * d,
      Math.cos(camState.azim) * Math.cos(camState.elev) * d
    );
    camera.lookAt(0, 0, 0);
    const t = performance.now() * 0.002;
    for (const s of steamPuffs) {
      s.position.y += s.userData.speed;
      const maxH = s.userData.maxH || 90;
      const frac = Math.min(1, Math.max(0, (s.position.y - s.userData.baseY) / maxH));
      if (s.userData.baseX !== undefined) {
        s.position.x = s.userData.baseX * (1 + frac * 0.16) + Math.sin(t + s.userData.phase) * 4;
        s.position.z = s.userData.baseZ * (1 + frac * 0.16);
      }
      const sc = 0.75 + frac * 0.9;
      s.scale.set(sc, sc, sc);
      if (s.position.y > s.userData.baseY + maxH) s.position.y = s.userData.baseY;
    }
    renderer.render(scene, camera);
  }
  threeCtx = {
    raf: 0,
    updateHighlight,
    renderOnce: () => renderer.render(scene, camera),
    cleanup: () => { detachRay(); cleanupBase(); },
  };
  threeCtx.raf = requestAnimationFrame(tick);
}

// ------------------------- HiDPI 2D Engineering Canvas -------------------------
function prepCanvas2D(canvas) {
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const w = canvas.clientWidth || 760;
  const h = canvas.clientHeight || 440;
  if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
  }
  const ctx = canvas.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  // Dark CAD background + blueprint grid
  ctx.fillStyle = "#0a1222";
  ctx.fillRect(0, 0, w, h);
  ctx.strokeStyle = "rgba(30, 48, 78, 0.55)";
  ctx.lineWidth = 1;
  ctx.beginPath();
  for (let gx = 0; gx < w; gx += 40) { ctx.moveTo(gx, 0); ctx.lineTo(gx, h); }
  for (let gy = 0; gy < h; gy += 40) { ctx.moveTo(0, gy); ctx.lineTo(w, gy); }
  ctx.stroke();
  return { ctx, w, h };
}

function drawHatch(ctx, x, y, w, h, color = "rgba(226,232,240,0.20)", step = 8) {
  ctx.save();
  ctx.beginPath();
  ctx.rect(x, y, w, h);
  ctx.clip();
  ctx.strokeStyle = color;
  ctx.lineWidth = 1;
  ctx.beginPath();
  for (let i = -h; i < w + h; i += step) {
    ctx.moveTo(x + i, y);
    ctx.lineTo(x + i - h, y + h);
  }
  ctx.stroke();
  ctx.restore();
}

function cylGrad(ctx, y0, y1, hex, alpha = 1) {
  const g = ctx.createLinearGradient(0, y0, 0, y1);
  g.addColorStop(0, shadeHex(hex, 0.72));
  g.addColorStop(0.28, shadeHex(hex, 1.24));
  g.addColorStop(0.65, shadeHex(hex, 0.92));
  g.addColorStop(1, shadeHex(hex, 0.58));
  ctx.globalAlpha = alpha;
  return g;
}

function render2DView() {
  if (!currentData) return;
  const canvas = document.getElementById("view-2d");
  if (!canvas || canvas.classList.contains("hidden")) return;
  const { ctx, w, h } = prepCanvas2D(canvas);
  hitBoxes2D = [];
  chartScrub = null;

  if (currentData.kind === "univ") {
    render2DBondGraph(ctx, w, h, currentData.graph, currentData.trace);
  } else if (currentMode === "iso") {
    render2DIsometric(ctx, w, h, currentData.scene);
  } else {
    render2DCutaway(ctx, w, h, currentData.scene);
  }
}

function render2DCutaway(ctx, w, h, scene) {
  if (!scene || !scene.parts) return;
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
  for (const p of scene.parts) {
    const pr = p.primitive;
    const c = pr.center || { x: 0, y: 0, z: 0 };
    const r = pr.outer_radius_mm || pr.pitch_radius_mm || pr.radius_mm || (pr.size_y ? pr.size_y * 0.5 : 20);
    const l = (pr.length_mm || pr.size_x || 20) * 0.5;
    minX = Math.min(minX, c.x - l);
    maxX = Math.max(maxX, c.x + l);
    minY = Math.min(minY, c.y - r);
    maxY = Math.max(maxY, c.y + r);
  }
  const padX = 72, padTop = 76, padBot = 62;
  const scale = Math.min((w - padX * 2) / Math.max(80, maxX - minX), (h - padTop - padBot) / Math.max(80, maxY - minY)) * 0.92;
  const midX = (minX + maxX) * 0.5;
  const midY = (minY + maxY) * 0.5;
  const cxOff = 0, cyOff = (padTop - padBot) * 0.5;
  const tx = (wx) => w * 0.5 + cxOff + (wx - midX) * scale;
  const ty = (wy) => h * 0.5 + cyOff - (wy - midY) * scale;

  // Dashed centerline
  ctx.save();
  ctx.setLineDash([8, 5]);
  ctx.strokeStyle = "rgba(148,163,184,0.45)";
  ctx.beginPath();
  ctx.moveTo(24, ty(0));
  ctx.lineTo(w - 24, ty(0));
  ctx.stroke();
  ctx.restore();

  const ordered = [...scene.parts].sort((a, b) => (a.is_housing ? -1 : 1) - (b.is_housing ? -1 : 1));
  const labels = [];

  for (const p of ordered) {
    const pr = p.primitive;
    const c = pr.center || { x: 0, y: 0, z: 0 };
    const rOut = pr.outer_radius_mm || pr.pitch_radius_mm || pr.radius_mm || (pr.size_y ? pr.size_y * 0.5 : 18);
    const rIn = pr.inner_radius_mm || 0;
    const len = pr.length_mm || pr.size_x || 20;
    const isBad = isBadSeverity(p.violation_severity);
    const isHi = hoveredId === p.part_id;
    const baseHex = isBad ? "#f43f5e" : p.color_hex;

    const x0 = tx(c.x - len * 0.5);
    const rw = Math.max(3, len * scale);
    const yTop0 = ty(c.y + rOut);
    const yTop1 = ty(c.y + rIn);
    const yBot0 = ty(c.y - rIn);
    const yBot1 = ty(c.y - rOut);

    if (rIn > 0.2) {
      const th = Math.max(2, yTop1 - yTop0);
      const bh = Math.max(2, yBot1 - yBot0);
      ctx.fillStyle = cylGrad(ctx, yTop0, yTop1, baseHex, p.is_housing ? 0.52 : 0.94);
      ctx.fillRect(x0, yTop0, rw, th);
      ctx.fillStyle = cylGrad(ctx, yBot0, yBot1, baseHex, p.is_housing ? 0.52 : 0.94);
      ctx.fillRect(x0, yBot0, rw, bh);
      ctx.globalAlpha = 1;

      if (p.is_housing || p.archetype_id === "internal_ring_gear") {
        drawHatch(ctx, x0, yTop0, rw, th, "rgba(226,232,240,0.22)", 7);
        drawHatch(ctx, x0, yBot0, rw, bh, "rgba(226,232,240,0.22)", 7);
      }
      if (p.archetype_id === "rolling_bearing") {
        const br = Math.max(3, Math.min(th, rw) * 0.36);
        for (const cy of [yTop0 + th * 0.5, yBot0 + bh * 0.5]) {
          const rg = ctx.createRadialGradient(x0 + rw * 0.4, cy - br * 0.3, 1, x0 + rw * 0.5, cy, br);
          rg.addColorStop(0, "#ffffff");
          rg.addColorStop(1, "#475569");
          ctx.fillStyle = rg;
          ctx.beginPath();
          ctx.arc(x0 + rw * 0.5, cy, br, 0, Math.PI * 2);
          ctx.fill();
        }
      }
      if (p.archetype_id === "wet_clutch_pack") {
        const plates = 7;
        for (let k = 1; k < plates; k++) {
          const lx = x0 + (rw * k) / plates;
          ctx.strokeStyle = k % 2 === 0 ? "#f8fafc" : "#1e293b";
          ctx.lineWidth = 1.6;
          ctx.beginPath();
          ctx.moveTo(lx, yTop0); ctx.lineTo(lx, yTop1);
          ctx.moveTo(lx, yBot0); ctx.lineTo(lx, yBot1);
          ctx.stroke();
        }
      }
      if (p.archetype_id === "spur_gear" || p.archetype_id === "internal_ring_gear") {
        ctx.strokeStyle = "rgba(15,23,42,0.7)";
        ctx.lineWidth = 1;
        for (let k = 1; k < 6; k++) {
          const lx = x0 + (rw * k) / 6;
          ctx.beginPath();
          ctx.moveTo(lx, yTop0); ctx.lineTo(lx, yTop0 + 4);
          ctx.moveTo(lx, yBot1); ctx.lineTo(lx, yBot1 - 4);
          ctx.stroke();
        }
      }

      ctx.strokeStyle = isHi ? "#38bdf8" : isBad ? "#f43f5e" : "rgba(226,232,240,0.5)";
      ctx.lineWidth = isHi ? 2.5 : isBad ? 2 : 1;
      ctx.strokeRect(x0, yTop0, rw, th);
      ctx.strokeRect(x0, yBot0, rw, bh);
      hitBoxes2D.push({ x: x0, y: yTop0, w: rw, h: th, part: p });
      hitBoxes2D.push({ x: x0, y: yBot0, w: rw, h: bh, part: p });
    } else {
      const sh = Math.max(4, yBot1 - yTop0);
      ctx.fillStyle = cylGrad(ctx, yTop0, yBot1, baseHex, 0.96);
      ctx.fillRect(x0, yTop0, rw, sh);
      ctx.globalAlpha = 1;
      ctx.strokeStyle = isHi ? "#38bdf8" : isBad ? "#f43f5e" : "rgba(226,232,240,0.55)";
      ctx.lineWidth = isHi ? 2.5 : isBad ? 2 : 1;
      ctx.strokeRect(x0, yTop0, rw, sh);
      hitBoxes2D.push({ x: x0, y: yTop0, w: rw, h: sh, part: p });
    }

    // Spin indicator arrow + RPM
    if (!p.is_housing && Math.abs(p.omega_rad_s) > 0.05) {
      const ax = x0 + rw * 0.5;
      const ay = ty(c.y + rOut * 0.4);
      const dir = p.omega_rad_s > 0 ? 1 : -1;
      ctx.strokeStyle = p.omega_rad_s > 0 ? "#34d399" : "#fbbf24";
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.moveTo(ax - 9 * dir, ay); ctx.lineTo(ax + 9 * dir, ay);
      ctx.lineTo(ax + 4 * dir, ay - 4); ctx.moveTo(ax + 9 * dir, ay);
      ctx.lineTo(ax + 4 * dir, ay + 4);
      ctx.stroke();
    }

    if (!p.is_housing) {
      labels.push({ x: x0 + rw * 0.5, y: yTop0, text: p.name.split(" (")[0], bad: isBad, hi: isHi, id: p.part_id });
    }
  }

  // Collision-free multi-row shelf-packed callout labels above/below the assembly
  ctx.font = "10px system-ui, sans-serif";
  labels.sort((a, b) => a.x - b.x);
  const topShelves = [[], [], []];
  const botShelves = [[], [], []];
  const topYs = [42, 56, 70];
  const botYs = [h - 14, h - 30, h - 46];
  const padGap = 10;

  const placeInShelves = (shelves, x0, x1) => {
    for (let s = 0; s < shelves.length; s++) {
      if (!shelves[s].some(([a, b]) => !(x1 + padGap < a || x0 - padGap > b))) {
        shelves[s].push([x0, x1]);
        return s;
      }
    }
    return shelves.length - 1;
  };

  labels.forEach((l, idx) => {
    const isTop = idx % 2 === 0;
    const tw = ctx.measureText(l.text).width;
    const lx = Math.max(10, Math.min(w - tw - 10, l.x - tw * 0.5));
    const shelf = placeInShelves(isTop ? topShelves : botShelves, lx, lx + tw);
    const ly = isTop ? topYs[shelf] : botYs[shelf];
    const anchorY = isTop ? l.y : h * 0.5 + 32;
    ctx.strokeStyle = l.hi ? "#38bdf8" : l.bad ? "rgba(244,63,94,0.8)" : "rgba(148,163,184,0.38)";
    ctx.lineWidth = l.hi ? 1.5 : 1;
    ctx.beginPath();
    ctx.moveTo(l.x, anchorY);
    ctx.lineTo(l.x, isTop ? ly + 4 : ly - 10);
    ctx.lineTo(lx + tw * 0.5, isTop ? ly + 4 : ly - 10);
    ctx.stroke();

    ctx.fillStyle = "rgba(8,13,24,0.86)";
    ctx.fillRect(lx - 3, ly - 10, tw + 6, 13);
    ctx.fillStyle = l.hi ? "#38bdf8" : l.bad ? "#fda4af" : "#e2e8f0";
    ctx.fillText(l.text, lx, ly);
  });

  // Scale bar (100 mm)
  const sbW = 100 * scale;
  ctx.strokeStyle = "#94a3b8";
  ctx.lineWidth = 2;
  ctx.beginPath();
  ctx.moveTo(20, h - 38); ctx.lineTo(20 + sbW, h - 38);
  ctx.moveTo(20, h - 42); ctx.lineTo(20, h - 34);
  ctx.moveTo(20 + sbW, h - 42); ctx.lineTo(20 + sbW, h - 34);
  ctx.stroke();
  ctx.fillStyle = "#94a3b8";
  ctx.font = "10px system-ui, sans-serif";
  ctx.fillText("100 mm", 20 + sbW * 0.5 - 18, h - 44);
}

function render2DIsometric(ctx, w, h, scene) {
  if (!scene || !scene.parts) return;
  let maxSpan = 160;
  for (const p of scene.parts) {
    const pr = p.primitive;
    const r = pr.outer_radius_mm || pr.pitch_radius_mm || pr.radius_mm || 20;
    const l = (pr.length_mm || pr.size_x || 20) * 0.5;
    maxSpan = Math.max(maxSpan, (Math.abs(pr.center?.x || 0) + l) * 1.9, r * 2.2);
  }
  const scale = (Math.min(w, h) * 0.78) / (maxSpan * 0.92);
  const proj = (x, y, z) => [
    w * 0.5 + (x * 0.80 - z * 0.58) * scale,
    h * 0.5 - (y * 0.88 + x * 0.24 + z * 0.34) * scale,
  ];

  const ordered = [...scene.parts].sort((a, b) => ((a.primitive.center?.x || 0) - (b.primitive.center?.x || 0)));
  for (const p of ordered) {
    const pr = p.primitive;
    const c = pr.center || { x: 0, y: 0, z: 0 };
    const rOut = pr.outer_radius_mm || pr.pitch_radius_mm || pr.radius_mm || 20;
    const rIn = pr.inner_radius_mm || 0;
    const len = pr.length_mm || pr.size_x || 20;
    const isBad = isBadSeverity(p.violation_severity);
    const isHi = hoveredId === p.part_id;
    const strokeCol = isHi ? "#38bdf8" : isBad ? "#f43f5e" : p.is_housing ? "rgba(148,163,184,0.45)" : p.color_hex;
    const maxA = p.is_housing ? Math.PI * 1.38 : Math.PI * 2;
    const segs = 32;

    ctx.strokeStyle = strokeCol;
    ctx.lineWidth = isHi ? 2.4 : isBad ? 2 : p.is_housing ? 1 : 1.5;

    const radii = rIn > 2 && !p.is_housing ? [rOut, rIn] : [rOut];
    for (const rad of radii) {
      for (const rx of [c.x - len * 0.5, c.x + len * 0.5]) {
        ctx.beginPath();
        for (let k = 0; k <= segs; k++) {
          const a = (k / segs) * maxA;
          const [px, py] = proj(rx, c.y + Math.cos(a) * rad, c.z + Math.sin(a) * rad);
          if (k === 0) ctx.moveTo(px, py);
          else ctx.lineTo(px, py);
        }
        ctx.stroke();
      }
    }
    for (let k = 0; k <= segs; k += 4) {
      const a = (k / segs) * maxA;
      const [p0x, p0y] = proj(c.x - len * 0.5, c.y + Math.cos(a) * rOut, c.z + Math.sin(a) * rOut);
      const [p1x, p1y] = proj(c.x + len * 0.5, c.y + Math.cos(a) * rOut, c.z + Math.sin(a) * rOut);
      ctx.beginPath();
      ctx.moveTo(p0x, p0y); ctx.lineTo(p1x, p1y);
      ctx.stroke();
    }
    const [cx, cy] = proj(c.x, c.y, c.z);
    hitBoxes2D.push({ x: cx - rOut * scale * 0.5, y: cy - rOut * scale * 0.5, w: rOut * scale, h: rOut * scale, part: p });
  }

  // Axis triad
  const ox = 46, oy = h - 42;
  const drawAxis = (dx, dy, col, lbl) => {
    ctx.strokeStyle = col; ctx.fillStyle = col; ctx.lineWidth = 2;
    ctx.beginPath(); ctx.moveTo(ox, oy); ctx.lineTo(ox + dx, oy + dy); ctx.stroke();
    ctx.font = "bold 11px system-ui, sans-serif";
    ctx.fillText(lbl, ox + dx * 1.18 - 4, oy + dy * 1.18 + 4);
  };
  drawAxis(28, -8, "#f43f5e", "X");
  drawAxis(0, -30, "#34d399", "Y");
  drawAxis(-20, 12, "#38bdf8", "Z");
}

function render2DBondGraph(ctx, w, h, graph, trace) {
  const unit = inferUnit(graph);
  const badNodes = new Set();
  for (const v of [...trace.scap.violations, ...trace.exergy.violations]) {
    if (isBadSeverity(v.severity)) for (const nid of v.nodes || []) badNodes.add(nid);
  }

  if (graph.spatial_layers && graph.spatial_layers.length) {
    const snapIdx = scrubFrac != null
      ? Math.round(scrubFrac * Math.max(0, trace.snapshots.length - 1))
      : Math.floor(trace.snapshots.length * 0.45);
    const snap = trace.snapshots[Math.min(trace.snapshots.length - 1, Math.max(0, snapIdx))];

    const topH = h * 0.52;
    const sumThick = graph.spatial_layers.reduce((a, l) => a + l.thickness_mm, 0) || 1;
    const maxW = Math.max(...graph.spatial_layers.map((l) => l.width_mm), 1);
    const usableH = topH - 68;
    let curY = 56;

    if (snap && Number.isFinite(snap.t_s)) {
      ctx.font = "10.5px system-ui, sans-serif";
      ctx.fillStyle = "#94a3b8";
      ctx.textAlign = "left";
      ctx.fillText(`Snapshot @ t = ${snap.t_s.toFixed(0)} s / ${(trace.duration_s || 0).toFixed(0)} s`, 112, 49);
    }

    // Determine dynamic colorbar range
    let cbMin = 10, cbMax = 250;
    const allPeaks = graph.spatial_layers.map((l) => trace.peak_efforts[l.node_id] ?? 22);
    if (Math.max(...allPeaks) > 300) {
      cbMin = Math.min(-180, ...allPeaks);
      cbMax = Math.max(...allPeaks) * 1.05;
    }

    for (let i = 0; i < graph.spatial_layers.length; i++) {
      const l = graph.spatial_layers[i];
      const lh = Math.max(22, (l.thickness_mm / sumThick) * usableH);
      const lw = Math.max(120, (l.width_mm / maxW) * (w - 250));
      const x0 = 112;
      const temp = snap?.efforts?.[l.node_id] ?? trace.peak_efforts[l.node_id] ?? 22;
      const clamped = !!snap?.clamped_nodes?.includes(l.node_id);
      const bad = badNodes.has(l.node_id);
      const hi = hoveredId === l.node_id;
      const hex = thermalHex(temp, clamped, cbMin, cbMax);

      ctx.fillStyle = cylGrad(ctx, curY, curY + lh, hex, 0.96);
      ctx.fillRect(x0, curY, lw, lh);
      ctx.globalAlpha = 1;
      ctx.strokeStyle = hi ? "#38bdf8" : bad ? "#f43f5e" : "rgba(226,232,240,0.65)";
      ctx.lineWidth = hi ? 3 : bad ? 2 : 1;
      ctx.strokeRect(x0, curY, lw, lh);

      // Left label + center temp readout
      ctx.font = "bold 11.5px system-ui, sans-serif";
      ctx.fillStyle = "#e2e8f0";
      ctx.textAlign = "right";
      ctx.fillText(l.label, x0 - 12, curY + lh * 0.5 + 4);
      ctx.textAlign = "left";
      ctx.fillStyle = clamped ? "#67e8f9" : "#f8fafc";
      const readout = `${temp.toFixed(1)} ${unit}${clamped ? "  [CLAMPED]" : ""}`;
      ctx.fillText(readout, x0 + lw + 12, curY + lh * 0.5 + 4);

      if (clamped) {
        // Stylized steam wisps
        ctx.strokeStyle = "rgba(34,211,238,0.65)";
        ctx.lineWidth = 1.6;
        for (let sx = x0 + 24; sx < x0 + lw - 24; sx += 34) {
          ctx.beginPath();
          ctx.moveTo(sx, curY);
          ctx.quadraticCurveTo(sx - 6, curY - 6, sx + 2, curY - 12);
          ctx.stroke();
        }
      }

      hitBoxes2D.push({
        x: x0, y: curY, w: lw, h: lh,
        customMeta: { id: l.node_id, name: l.label, arch: clamped ? "phase clamp active" : "thermal layer", val: readout, bad, sev: bad ? "FAULT" : clamped ? "CLAMP" : "OK" },
      });
      curY += lh + 4;
    }

    // Temperature Colorbar on right
    const cbX = w - 66, cbY0 = 56, cbY1 = topH - 12;
    ctx.font = "9.5px system-ui, sans-serif";
    ctx.fillStyle = "#94a3b8";
    ctx.textAlign = "center";
    ctx.fillText("Thermal", cbX + 7, 49);
    ctx.textAlign = "left";
    const cg = ctx.createLinearGradient(0, cbY0, 0, cbY1);
    cg.addColorStop(0, thermalHex(cbMax, false, cbMin, cbMax));
    cg.addColorStop(0.35, thermalHex(cbMin + (cbMax - cbMin) * 0.65, false, cbMin, cbMax));
    cg.addColorStop(0.7, thermalHex(cbMin + (cbMax - cbMin) * 0.30, false, cbMin, cbMax));
    cg.addColorStop(1, thermalHex(cbMin, false, cbMin, cbMax));
    ctx.fillStyle = cg;
    ctx.fillRect(cbX, cbY0, 14, cbY1 - cbY0);
    ctx.strokeStyle = "#64748b";
    ctx.lineWidth = 1;
    ctx.strokeRect(cbX, cbY0, 14, cbY1 - cbY0);
    ctx.font = "10px system-ui, sans-serif";
    ctx.fillStyle = "#cbd5e1";
    ctx.fillText(`${cbMax.toFixed(0)}${unit}`, cbX + 18, cbY0 + 8);
    ctx.fillText(`${((cbMin + cbMax) * 0.5).toFixed(0)}${unit}`, cbX + 18, (cbY0 + cbY1) * 0.5 + 3);
    ctx.fillText(`${cbMin.toFixed(0)}${unit}`, cbX + 18, cbY1);

    // Publication Time-Series Chart below
    const cx0 = 58, cx1 = w - 26, cy0 = topH + 14, cy1 = h - 30;
    const layerIds = graph.spatial_layers.map((l) => l.node_id);
    const series = graph.spatial_layers.map((l, i) => ({
      id: l.node_id, label: l.label, color: CURVE_COLORS[i % CURVE_COLORS.length],
    }));
    drawTimeSeriesChart(ctx, cx0, cy0, cx1, cy1, graph, trace, series, unit, layerIds);
  } else {
    // Non-layered BondGraph schematic (top 58%) + sparkline (bottom 38%)
    const schH = h * 0.56;
    const n = Math.max(1, graph.nodes.length);
    const cx = w * 0.5, cy = schH * 0.53;
    const rx = Math.min(w * 0.38, 250), ry = Math.min(schH * 0.34, 92);
    const pos = new Map();
    graph.nodes.forEach((node, i) => {
      const a = (i / n) * Math.PI * 2 - Math.PI * 0.5;
      pos.set(node.id, [cx + Math.cos(a) * rx, cy + Math.sin(a) * ry]);
    });
    for (const b of graph.bonds) {
      const p0 = pos.get(b.from_node), p1 = pos.get(b.to_node);
      if (!p0 || !p1) continue;
      const conflict = trace.scap.bond_causality?.[b.id] === "conflict";
      ctx.strokeStyle = conflict ? "#f43f5e" : "rgba(148,163,184,0.55)";
      ctx.lineWidth = conflict ? 2.6 : 1.4;
      ctx.beginPath(); ctx.moveTo(p0[0], p0[1]); ctx.lineTo(p1[0], p1[1]); ctx.stroke();
    }
    for (const node of graph.nodes) {
      const [px, py] = pos.get(node.id);
      const bad = badNodes.has(node.id);
      const hi = hoveredId === node.id;
      const kn = node.kind?.kind || "";
      const [col, sym] =
        kn === "effort_source" ? ["#38bdf8", "Se"] :
        kn === "flow_source" ? ["#0ea5e9", "Sf"] :
        kn === "compliance" ? ["#fb923c", "C"] :
        kn === "inertia" ? ["#a78bfa", "I"] :
        kn === "resistor" ? ["#fbbf24", "R"] :
        kn === "transformer" ? ["#2dd4bf", "TF"] :
        kn === "gyrator" ? ["#f472b6", "GY"] :
        kn === "threshold_clamp" ? ["#22d3ee", "CL"] :
        kn === "threshold_sensor" ? ["#facc15", "SN"] :
        kn === "ground" ? ["#34d399", "G"] :
        kn === "junction0" ? ["#94a3b8", "0"] : ["#94a3b8", "1"];

      ctx.fillStyle = bad ? "#f43f5e" : col;
      ctx.beginPath();
      ctx.roundRect(px - 20, py - 13, 40, 26, 6);
      ctx.fill();
      ctx.strokeStyle = hi ? "#ffffff" : bad ? "#fda4af" : "rgba(15,23,42,0.8)";
      ctx.lineWidth = hi ? 2.8 : 1.5;
      ctx.stroke();

      ctx.font = "bold 11px system-ui, sans-serif";
      ctx.fillStyle = "#08101f";
      ctx.textAlign = "center";
      ctx.fillText(sym, px, py + 4);
      ctx.font = "10px system-ui, sans-serif";
      ctx.fillStyle = "#cbd5e1";
      ctx.fillText(node.id, px, py + 24);
      ctx.textAlign = "left";

      const pk = trace.peak_efforts[node.id];
      hitBoxes2D.push({
        x: px - 20, y: py - 13, w: 40, h: 26,
        customMeta: { id: node.id, name: node.name || node.id, arch: kn, val: pk != null ? `peak ${pk.toFixed(2)} ${unit}` : "", bad, sev: bad ? "FAULT" : "OK" },
      });
    }

    // Bottom dynamic curve chart for C/I nodes
    const dynNodes = graph.nodes.filter((nd) => nd.kind?.kind === "compliance" || nd.kind?.kind === "inertia").slice(0, 4);
    const series = dynNodes.map((nd, i) => ({ id: nd.id, label: nd.id, color: CURVE_COLORS[i % CURVE_COLORS.length] }));
    if (series.length) {
      drawTimeSeriesChart(ctx, 58, schH + 10, w - 26, h - 28, graph, trace, series, unit, series.map((s) => s.id));
    }
  }
}

function drawTimeSeriesChart(ctx, cx0, cy0, cx1, cy1, graph, trace, series, unit, targetIds) {
  ctx.fillStyle = "rgba(8, 13, 24, 0.90)";
  ctx.fillRect(cx0, cy0, cx1 - cx0, cy1 - cy0);
  ctx.strokeStyle = "#334155";
  ctx.lineWidth = 1;
  ctx.strokeRect(cx0, cy0, cx1 - cx0, cy1 - cy0);

  let yMin = Infinity, yMax = -Infinity;
  for (const s of trace.snapshots || []) {
    for (const id of targetIds) {
      const v = s.efforts?.[id];
      if (Number.isFinite(v)) { yMin = Math.min(yMin, v); yMax = Math.max(yMax, v); }
    }
  }
  const refLines = [];
  for (const nd of graph.nodes || []) {
    const k = nd.kind || {};
    if (k.kind === "threshold_clamp" && k.direction !== "one_way_forward" && Number.isFinite(k.threshold_effort)) {
      const hit = graph.bonds.some((b) => (b.from_node === nd.id && targetIds.includes(b.to_node)) || (b.to_node === nd.id && targetIds.includes(b.from_node)));
      if (hit) {
        refLines.push({ v: k.threshold_effort, col: "rgba(34,211,238,0.8)", lbl: `${k.threshold_effort.toFixed(0)}${unit} clamp` });
        yMin = Math.min(yMin, k.threshold_effort);
        yMax = Math.max(yMax, k.threshold_effort);
      }
    } else if (k.kind === "threshold_sensor" && Number.isFinite(k.threshold_effort)) {
      const hit = graph.bonds.some((b) => (b.from_node === nd.id && targetIds.includes(b.to_node)) || (b.to_node === nd.id && targetIds.includes(b.from_node)));
      if (hit) {
        const col = k.severity_on_hit === "fatal" ? "rgba(244,63,94,0.85)" : "rgba(251,191,36,0.8)";
        const tag = String(k.label || "limit").split("_")[0].toLowerCase();
        refLines.push({ v: k.threshold_effort, col, lbl: `${k.threshold_effort.toFixed(0)}${unit} ${tag}` });
        yMin = Math.min(yMin, k.threshold_effort);
        yMax = Math.max(yMax, k.threshold_effort);
      }
    }
  }
  if (!Number.isFinite(yMin) || !Number.isFinite(yMax)) { yMin = 0; yMax = 100; }
  const span = Math.max(10, yMax - yMin);
  const pMin = yMin - span * 0.08;
  const pMax = yMax + span * 0.12;
  const mapY = (v) => cy1 - ((v - pMin) / (pMax - pMin)) * (cy1 - cy0);

  // Horizontal grid + Y-axis labels
  ctx.font = "10px system-ui, sans-serif";
  ctx.fillStyle = "#94a3b8";
  ctx.textAlign = "right";
  for (let i = 0; i <= 4; i++) {
    const u = i / 4;
    const val = pMin + (pMax - pMin) * u;
    const py = cy1 - u * (cy1 - cy0);
    ctx.strokeStyle = "rgba(51,65,85,0.45)";
    ctx.beginPath(); ctx.moveTo(cx0, py); ctx.lineTo(cx1, py); ctx.stroke();
    ctx.fillText(`${val.toFixed(0)}${unit}`, cx0 - 6, py + 3);
  }
  ctx.textAlign = "left";
  // X-axis ticks
  const dur = trace.duration_s || 1;
  ctx.fillText("0 s", cx0, cy1 + 14);
  ctx.textAlign = "center";
  ctx.fillText(`${(dur * 0.5).toFixed(0)} s`, (cx0 + cx1) * 0.5, cy1 + 14);
  ctx.textAlign = "right";
  ctx.fillText(`${dur.toFixed(0)} s`, cx1, cy1 + 14);
  ctx.textAlign = "left";

  // Threshold dashed lines with horizontally staggered pill labels (zero overlap)
  ctx.save();
  ctx.setLineDash([6, 4]);
  const rCount = Math.max(1, refLines.length);
  refLines.forEach((r, ri) => {
    const ry = mapY(r.v);
    ctx.strokeStyle = r.col;
    ctx.lineWidth = 1.2;
    ctx.beginPath(); ctx.moveTo(cx0, ry); ctx.lineTo(cx1, ry); ctx.stroke();
    ctx.setLineDash([]);
    const tw = ctx.measureText(r.lbl).width;
    const usableW = Math.max(0, (cx1 - cx0) - tw - 18);
    const lx = cx0 + 8 + (usableW * ri) / rCount;
    const ly = Math.max(cy0 + 13, ry - 4);
    ctx.fillStyle = "rgba(8, 13, 24, 0.88)";
    ctx.fillRect(lx - 3, ly - 10, tw + 6, 12);
    ctx.fillStyle = r.col;
    ctx.fillText(r.lbl, lx, ly);
    ctx.setLineDash([6, 4]);
  });
  ctx.restore();

  // Curves
  const snaps = trace.snapshots || [];
  if (snaps.length >= 2) {
    series.forEach((s) => {
      const hi = hoveredId === s.id;
      ctx.strokeStyle = s.color;
      ctx.lineWidth = hi ? 3.2 : hoveredId ? 1.2 : 2.1;
      ctx.globalAlpha = hoveredId && !hi ? 0.32 : 1;
      ctx.beginPath();
      let started = false;
      snaps.forEach((sp, i) => {
        const v = sp.efforts?.[s.id];
        if (!Number.isFinite(v)) return;
        const px = cx0 + (i / (snaps.length - 1)) * (cx1 - cx0);
        const py = mapY(v);
        if (!started) { ctx.moveTo(px, py); started = true; }
        else ctx.lineTo(px, py);
      });
      ctx.stroke();
      ctx.globalAlpha = 1;
    });
  }

  // Interactive scrub crosshair
  if (scrubFrac != null && snaps.length >= 2) {
    const sx = cx0 + scrubFrac * (cx1 - cx0);
    ctx.strokeStyle = "rgba(248,250,252,0.7)";
    ctx.lineWidth = 1;
    ctx.beginPath(); ctx.moveTo(sx, cy0); ctx.lineTo(sx, cy1); ctx.stroke();
  }

  // In-chart curve legend (top-right)
  let lx = cx1 - 8;
  ctx.textAlign = "right";
  ctx.font = "10.5px system-ui, sans-serif";
  for (let i = series.length - 1; i >= 0; i--) {
    const s = series[i];
    const tw = ctx.measureText(s.label).width;
    ctx.fillStyle = "#e2e8f0";
    ctx.fillText(s.label, lx, cy0 + 13);
    ctx.fillStyle = s.color;
    ctx.fillRect(lx - tw - 14, cy0 + 5, 10, 7);
    lx -= tw + 24;
  }
  ctx.textAlign = "left";

  chartScrub = { cx0, cx1, cy0, cy1, snaps, series, unit };
}

// 2D mouse hover & scrub handler
function bindCanvas2DEvents() {
  const canvas = document.getElementById("view-2d");
  canvas.addEventListener("mousemove", (e) => {
    const rect = canvas.getBoundingClientRect();
    const mx = e.clientX - rect.left;
    const my = e.clientY - rect.top;

    // Sparkline scrub crosshair
    if (chartScrub && mx >= chartScrub.cx0 && mx <= chartScrub.cx1 && my >= chartScrub.cy0 && my <= chartScrub.cy1) {
      scrubFrac = Math.max(0, Math.min(1, (mx - chartScrub.cx0) / (chartScrub.cx1 - chartScrub.cx0)));
      const idx = Math.round(scrubFrac * (chartScrub.snaps.length - 1));
      const sp = chartScrub.snaps[idx];
      const rows = chartScrub.series
        .map((s) => `<span style="color:${s.color}">■</span> ${escHtml(s.label)}: <strong>${(sp.efforts?.[s.id] ?? 0).toFixed(1)} ${chartScrub.unit}</strong>`)
        .join("<br/>");
      showTooltip(mx, my, `<strong>t = ${(sp.t_s || 0).toFixed(1)} s</strong><br/>${rows}`);
      render2DView();
      return;
    }
    if (scrubFrac != null) { scrubFrac = null; render2DView(); }

    // Hit-test parts / layers (front-most last)
    for (let i = hitBoxes2D.length - 1; i >= 0; i--) {
      const hb = hitBoxes2D[i];
      if (mx >= hb.x && mx <= hb.x + hb.w && my >= hb.y && my <= hb.y + hb.h) {
        if (hb.customMeta) {
          setHighlight(hb.customMeta.id);
          showTooltip(mx, my, `<strong>${escHtml(hb.customMeta.name)}</strong><div class="tt-sub">${escHtml(hb.customMeta.arch)}</div><div>${escHtml(hb.customMeta.val)}</div><div class="${hb.customMeta.bad ? "tt-bad" : "tt-ok"}">${escHtml(hb.customMeta.sev)}</div>`);
        } else {
          const p = hb.part;
          const bad = isBadSeverity(p.violation_severity);
          const rpm = Math.abs(p.omega_rad_s) > 0.05 ? `${(p.omega_rad_s * 9.5493).toFixed(0)} RPM` : "stationary";
          setHighlight(p.part_id);
          showTooltip(mx, my, `<strong>${escHtml(p.name)}</strong><div class="tt-sub">${escHtml(p.archetype_id.replace(/_/g, " "))}</div><div>Spin: ${rpm}</div><div class="${bad ? "tt-bad" : "tt-ok"}">${escHtml((p.violation_severity || "ok").toUpperCase())}</div>`);
        }
        return;
      }
    }
    setHighlight(null);
    showTooltip(0, 0, null);
  });
  canvas.addEventListener("mouseleave", () => {
    scrubFrac = null;
    setHighlight(null);
    showTooltip(0, 0, null);
    render2DView();
  });
}

// ------------------------- Actions & SSE -------------------------
async function runCompile() {
  const text = document.getElementById("compile-input").value;
  const res = await fetch("/v3/compile", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ text }),
  });
  const c = await res.json();
  document.getElementById("compile-out").innerHTML = `
    <div class="item ${c.fault_detected ? "err" : "badge-ok"}"><strong>${escHtml(c.matched_domain)} / ${escHtml(c.matched_scenario)}</strong> (${c.compile_latency_us} µs)</div>
    <div class="item">${escHtml(c.intuition_block)}</div>
  `;
  currentData = { kind: "univ", graph: c.graph, name: c.matched_scenario, trace: c.trace };
  renderUniversalSummary({ graph: c.graph, trace: c.trace });
  renderLegend(currentData);
  await updateViewport();
}

async function runDeduce() {
  const desc = document.getElementById("deduce-input").value;
  const res = await fetch("/v3/deduce", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ description: desc }),
  });
  const d = await res.json();
  document.getElementById("deduce-out").innerHTML = `
    <div class="item"><strong>${d.deduced_archetype_ids.length} Archetypes</strong> (${d.proof_steps.length} proof steps): ${escHtml(d.deduced_archetype_ids.join(", "))}</div>
    ${d.proof_steps.slice(0, 8).map((s) => `<div class="item">${escHtml(s.from_node)} <em>--${escHtml(s.rel)}--&gt;</em> <strong>${escHtml(s.to_node)}</strong></div>`).join("")}
  `;
}

async function runDream() {
  const base = currentEntry.includes("steak") ? "steak" : currentEntry.includes("trans") ? "trans" : "hydraulic";
  const res = await fetch("/v3/dream/discover", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ problem: `Optimize ${base}`, base_scenario: base, num_mutations: 64 }),
  });
  const dr = await res.json();
  document.getElementById("dream-out").innerHTML = `
    <div class="item"><strong>${dr.total_evaluated}</strong> evals (${Math.round(dr.evals_per_sec)}/s) · <span class="err">${dr.rejected_physics_count} killed</span> · ${dr.accepted_count} survivors</div>
    ${dr.top_hypotheses.slice(0, 4).map((h) => `<div class="item"><strong>[${escHtml(h.status)}]</strong> ${escHtml(h.title)} (${(h.combined_score * 100).toFixed(0)}%)<br/><span style="color:#94a3b8">${escHtml(h.falsification_test)}</span></div>`).join("")}
  `;
  refreshHealth();
}

async function runTier2() {
  const res = await fetch("/v3/tier2/escalate", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ wet_surface: true, distill: true }),
  });
  const r = await res.json();
  document.getElementById("tier2-out").innerHTML = `
    <div class="item"><strong>${escHtml(r.backend)}</strong> (${r.tier2_latency_ms} ms)</div>
    <div class="item">Crust Peak — Tier 1: <strong>${r.crust_peak_tier1_c.toFixed(1)}°C</strong> | Tier 2 PDE: <strong>${r.crust_peak_tier2_c.toFixed(1)}°C</strong> | Agree: <strong class="${r.qualitative_agreement ? "badge-ok" : "badge-bad"}">${r.qualitative_agreement}</strong></div>
    ${r.distilled_warning ? `<div class="item warn">Distilled → Locira: ${escHtml(r.distilled_warning)}</div>` : ""}
  `;
}

async function syncActiveFromServer() {
  try {
    const res = await fetch(`/v3/active/state?t=${Date.now()}`);
    const d = await res.json();
    currentData = d;
    syncDropdownToData(d);
    if (d.kind === "univ") renderUniversalSummary(d);
    else renderKinematicsAndViolations(d);
    renderLegend(d);
    await updateViewport();
  } catch (_) {}
}

async function refreshDreamFromServer() {
  try {
    const res = await fetch("/v3/hypotheses?status=quarantined");
    const hyps = await res.json();
    if (hyps.length) {
      document.getElementById("dream-out").innerHTML = hyps
        .slice(0, 4)
        .map((h) => `<div class="item"><strong>[${escHtml(h.status)}]</strong> ${escHtml(h.title)} (${(h.combined_score * 100).toFixed(0)}%)<br/><span style="color:#94a3b8">${escHtml(h.falsification_test)}</span></div>`)
        .join("");
    }
    refreshHealth();
  } catch (_) {}
}

async function triggerReplay(btnId, url) {
  const btn = document.getElementById(btnId);
  btn.classList.add("playing");
  try {
    await fetch(url, { method: "POST" });
  } finally {
    btn.classList.remove("playing");
  }
}

function handleMindEvent(e, { syncViewport = true } = {}) {
  if (!e || !e.type) return;
  if (e.type === "thought_clause") appendStream(`THINK #${e.step}`, e.clause);
  else if (e.type === "part_spawned") appendStream("SPAWN", `${e.label} (${e.domain})`);
  else if (e.type === "model_updated") {
    appendStream("BUILD", `${e.name} (${e.part_count} parts)`, e.valid ? "badge-ok" : "warn");
    if (syncViewport) syncActiveFromServer();
  } else if (e.type === "fault_triggered") appendStream("FAULT", `${e.code}: ${e.message}`, "err");
  else if (e.type === "fault_resolved") appendStream("OK", e.message, "badge-ok");
  else if (e.type === "simulation_updated") {
    appendStream("SIM", e.summary, e.valid ? "badge-ok" : "err");
    if (syncViewport) syncActiveFromServer();
  } else if (e.type === "thalamus_nudge") appendStream("THALAMUS", `ρ=${e.rho.toFixed(2)} ${e.intuition}`, "warn");
  else if (e.type === "dream_complete") {
    appendStream("DREAM", `${e.total} evals, ${e.rejected} killed, ${e.winners} quarantined`);
    if (syncViewport) refreshDreamFromServer();
  }
}

async function loadRecentStream() {
  try {
    const res = await fetch(`/v3/stream/recent?t=${Date.now()}`);
    if (!res.ok) return;
    const list = await res.json();
    if (!Array.isArray(list) || !list.length) return;
    const box = document.getElementById("stream-out");
    if (box) box.innerHTML = "";
    for (const e of list) handleMindEvent(e, { syncViewport: false });
  } catch (_) {}
}

function connectSSE() {
  const statusEl = document.getElementById("sse-status");
  let openedOnce = false;
  const es = new EventSource("/v3/stream");
  es.onopen = () => {
    if (statusEl) {
      statusEl.textContent = "● Live Feed";
      statusEl.style.color = "#34d399";
    }
    if (openedOnce) {
      loadRecentStream();
      syncActiveFromServer();
    }
    openedOnce = true;
  };
  es.onerror = () => {
    if (statusEl) {
      statusEl.textContent = "○ Reconnecting…";
      statusEl.style.color = "#fbbf24";
    }
  };
  es.onmessage = (evt) => {
    try {
      handleMindEvent(JSON.parse(evt.data), { syncViewport: true });
    } catch (_) {}
  };
}

window.addEventListener("pagehide", () => {
  disposeThree();
  if (sharedRenderer && typeof sharedRenderer.dispose === "function") {
    sharedRenderer.dispose();
    sharedRenderer = null;
  }
});

window.addEventListener("DOMContentLoaded", () => {
  connectSSE();
  bindCanvas2DEvents();
  window.addEventListener("resize", () => {
    if (currentMode !== "3d") render2DView();
    else updateViewport();
  });

  document.getElementById("demo-select").addEventListener("change", (e) => loadSelection(e.target.value));
  document.getElementById("btn-compile").addEventListener("click", runCompile);
  document.getElementById("btn-deduce").addEventListener("click", runDeduce);
  document.getElementById("btn-dream").addEventListener("click", runDream);
  document.getElementById("btn-t2").addEventListener("click", runTier2);
  document.getElementById("btn-watch-build").addEventListener("click", () => triggerReplay("btn-watch-build", "/v3/session/replay/build?delay_ms=1400"));
  document.getElementById("btn-watch-trans").addEventListener("click", () => triggerReplay("btn-watch-trans", "/v3/session/replay/transmission?delay_ms=1200"));
  document.getElementById("btn-watch-steak").addEventListener("click", () => triggerReplay("btn-watch-steak", "/v3/session/replay/steak?delay_ms=1400"));
  document.getElementById("btn-reset-view").addEventListener("click", () => {
    camState.azim = 0.92;
    camState.elev = 0.30;
    camState.zoom = 1.0;
    camState.autoOrbit = true;
    scrubFrac = null;
    updateViewport();
  });

  document.getElementById("btn-export-png").addEventListener("click", (e) => {
    if (currentMode === "3d") {
      const c3d = document.getElementById("three-canvas");
      if (c3d && !c3d.classList.contains("hidden") && threeCtx) {
        e.preventDefault();
        if (threeCtx.renderOnce) threeCtx.renderOnce();
        const dl = document.createElement("a");
        dl.download = `locira-v3-3d-${Date.now()}.png`;
        dl.href = c3d.toDataURL("image/png");
        dl.click();
      }
    }
  });

  const modes = [["btn-cutaway", "cutaway"], ["btn-iso", "iso"], ["btn-3d", "3d"]];
  for (const [id, m] of modes) {
    document.getElementById(id).addEventListener("click", () => {
      currentMode = m;
      for (const [oid] of modes) document.getElementById(oid).classList.toggle("active", oid === id);
      updateViewport();
    });
  }

async function loadCatalogStats() {
  const cnt = document.getElementById("catalog-count");
  const sel = document.getElementById("catalog-category");
  try {
    const res = await fetch("/v3/archetypes/stats");
    const stats = await res.json();
    const total = stats.total || 0;
    const cats = Array.isArray(stats.by_category) ? stats.by_category : [];
    if (cnt) cnt.textContent = `${total.toLocaleString()} parts · ${cats.length} categories`;
    if (sel) {
      const prev = sel.value;
      sel.innerHTML = `<option value="">All Categories (${total.toLocaleString()})</option>` +
        cats.map(([k, v]) => `<option value="${escHtml(k)}">${escHtml(k.replace(/_/g, " "))} (${v})</option>`).join("");
      if (prev) sel.value = prev;
    }
  } catch (_) {}
}

async function runCatalogSearch(q = "", cat = "") {
  const box = document.getElementById("catalog-out");
  const cnt = document.getElementById("catalog-count");
  if (!box) return;
  try {
    const params = new URLSearchParams();
    if (q.trim()) params.set("q", q.trim());
    if (cat.trim()) params.set("category", cat.trim());
    params.set("limit", "60");
    const res = await fetch(`/v3/archetypes?${params.toString()}`);
    const items = await res.json();
    const list = Array.isArray(items) ? items : (items.archetypes || []);
    if (cnt && (q.trim() || cat.trim())) {
      cnt.textContent = list.length >= 60 ? "60+ shown" : `${list.length} match${list.length === 1 ? "" : "es"}`;
    }
    box.innerHTML = list.length
      ? list.map((a) => {
          const warn = a.failure_loops && a.failure_loops[0] && a.failure_loops[0].amygdala_warning
            ? `<div class="legend-sub" style="color:#fda4af">⚠ ${escHtml(a.failure_loops[0].amygdala_warning)}</div>`
            : "";
          return `<div class="item"><strong>${escHtml(a.name)}</strong> <span class="legend-sub">(${escHtml((a.category || "").replace(/_/g, " "))} · ${escHtml(a.primary_domain || "")} · ${escHtml(a.bond_class || "")})</span><div class="legend-sub">${escHtml(a.summary || "")}</div>${warn}</div>`;
        }).join("")
      : `<div class="empty-hint">No components matched "${escHtml(q || cat)}".</div>`;
  } catch (err) {
    box.innerHTML = `<div class="item err">Catalog error: ${escHtml(err.message || err)}</div>`;
  }
}

  refreshHealth();
  loadRecentStream();
  syncActiveFromServer().then(() => {
    if (!currentData) loadSelection("model:transmission-1st");
  }).catch(() => loadSelection("model:transmission-1st"));
  runDeduce();
  loadCatalogStats();
  runCatalogSearch("", "");
  const catBtn = document.getElementById("btn-catalog");
  const catIn = document.getElementById("catalog-search");
  const catSel = document.getElementById("catalog-category");
  if (catBtn && catIn) {
    const triggerCat = () => {
      const q = catIn.value;
      const c = catSel ? catSel.value : "";
      if (!q.trim() && !c.trim()) loadCatalogStats();
      runCatalogSearch(q, c);
    };
    catBtn.addEventListener("click", triggerCat);
    catIn.addEventListener("keydown", (e) => { if (e.key === "Enter") triggerCat(); });
    if (catSel) catSel.addEventListener("change", triggerCat);
  }
});
