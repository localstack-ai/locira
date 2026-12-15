/* 3D Retrace: Lead Researcher Finalist Fly-Through, Thin Intern Flag Lines, Rank Brightness, Anti-Glare Near-Fade & Warp/Linger Pacing. */
(function () {
  "use strict";
  var FG = (window.FG = window.FG || {});

  var INTERN_META = {
    permanent:  { label: "Neocortex",       color: "#60a5fa" },
    visual:     { label: "Occipital Lobe",  color: "#2dd4bf" },
    archivist:  { label: "Temporal Lobe",   color: "#fb923c" },
    associator: { label: "Hippocampus",     color: "#a855f7" },
    connector:  { label: "Corpus Callosum", color: "#34d399" },
    historian:  { label: "Basal Ganglia",   color: "#facc15" },
    auditor:    { label: "Amygdala",        color: "#f43f5e" },
  };

  function clamp(v, lo, hi) {
    return v < lo ? lo : (v > hi ? hi : v);
  }

  function smoothstep(edge0, edge1, x) {
    var t = clamp((x - edge0) / Math.max(0.0001, edge1 - edge0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
  }

  function expAlpha(lambda, dt) {
    return 1.0 - Math.exp(-lambda * Math.min(0.05, Math.max(0.0001, dt || 0.016)));
  }

  function wrapLines(ctx, text, maxW, maxLines) {
    var words = String(text || "").replace(/\s+/g, " ").trim().split(" ");
    var lines = [];
    var line = "";
    for (var i = 0; i < words.length; i++) {
      var test = line ? (line + " " + words[i]) : words[i];
      if (ctx.measureText(test).width > maxW && line) {
        lines.push(line);
        line = words[i];
        if (lines.length >= maxLines) break;
      } else {
        line = test;
      }
    }
    if (line && lines.length < maxLines) lines.push(line);
    if (lines.length === maxLines && words.length > 0) {
      var last = lines[maxLines - 1];
      if (last.length > 3) lines[maxLines - 1] = last.slice(0, Math.max(0, last.length - 1)) + "…";
    }
    return lines;
  }

  /* Sleek Lead Researcher ribbon shader with automatic camera near-fade (never blinds lens). */
  function createRibbonMaterial(colorHex) {
    var cA = new THREE.Color(colorHex || "#facc15");
    var cB = new THREE.Color("#38bdf8");
    return new THREE.ShaderMaterial({
      uniforms: {
        uTime: { value: 0.0 },
        uProgress: { value: 0.0 },
        uColorA: { value: cA },
        uColorB: { value: cB },
        uHeadColor: { value: new THREE.Color("#ffffff") },
      },
      vertexShader: [
        "varying vec2 vUv;",
        "varying vec3 vNormalView;",
        "varying vec3 vViewDir;",
        "varying float vCamDist;",
        "void main() {",
        "  vUv = uv;",
        "  vec4 mvPos = modelViewMatrix * vec4(position, 1.0);",
        "  vCamDist = length(mvPos.xyz);",
        "  vNormalView = normalize(normalMatrix * normal);",
        "  vViewDir = normalize(-mvPos.xyz);",
        "  gl_Position = projectionMatrix * mvPos;",
        "}",
      ].join("\n"),
      fragmentShader: [
        "uniform float uTime;",
        "uniform float uProgress;",
        "uniform vec3 uColorA;",
        "uniform vec3 uColorB;",
        "uniform vec3 uHeadColor;",
        "varying vec2 vUv;",
        "varying vec3 vNormalView;",
        "varying vec3 vViewDir;",
        "varying float vCamDist;",
        "void main() {",
        "  float nearFade = smoothstep(0.85, 2.6, vCamDist);",
        "  if (nearFade < 0.01) discard;",
        "  vec3 N = normalize(vNormalView);",
        "  vec3 V = normalize(vViewDir);",
        "  float rim = pow(1.0 - clamp(abs(dot(N, V)), 0.0, 1.0), 1.5);",
        "  float u = vUv.x;",
        "  float passed = step(u, uProgress);",
        "  float distHead = abs(u - uProgress);",
        "  float headGlow = exp(-pow(distHead * 48.0, 2.0));",
        "  float behind = clamp(uProgress - u, 0.0, 1.0);",
        "  float wake = passed * exp(-behind * 5.2);",
        "  float flow = 0.65 + 0.35 * sin(u * 68.0 - uTime * 4.2);",
        "  vec3 baseRail = mix(uColorA, uColorB, u) * (0.28 + 0.62 * rim) * flow;",
        "  vec3 litTrail = mix(uColorA, uHeadColor, 0.22 + 0.45 * wake) * (0.78 + 0.45 * rim);",
        "  vec3 col = mix(baseRail, litTrail, passed * 0.85) + uHeadColor * headGlow * 0.65;",
        "  float alpha = clamp((0.18 + 0.24 * rim + passed * 0.30 + wake * 0.26 + headGlow * 0.38) * nearFade, 0.0, 0.72);",
        "  gl_FragColor = vec4(col, alpha);",
        "}",
      ].join("\n"),
      transparent: true,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
      side: THREE.DoubleSide,
    });
  }

  /* Thin translucent intern recommendation thread with automatic camera near-fade. */
  function createInternThinLineMaterial(colorHex, baseOpacity) {
    return new THREE.ShaderMaterial({
      uniforms: {
        uColor: { value: new THREE.Color(colorHex || "#38bdf8") },
        uOpacity: { value: baseOpacity || 0.26 },
      },
      vertexShader: [
        "varying float vCamDist;",
        "void main() {",
        "  vec4 mvPos = modelViewMatrix * vec4(position, 1.0);",
        "  vCamDist = length(mvPos.xyz);",
        "  gl_Position = projectionMatrix * mvPos;",
        "}",
      ].join("\n"),
      fragmentShader: [
        "uniform vec3 uColor;",
        "uniform float uOpacity;",
        "varying float vCamDist;",
        "void main() {",
        "  float nearFade = smoothstep(0.9, 2.8, vCamDist);",
        "  if (nearFade < 0.01) discard;",
        "  gl_FragColor = vec4(uColor, uOpacity * nearFade);",
        "}",
      ].join("\n"),
      transparent: true,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
    });
  }

  function mediaKindOf(item) {
    if (!item) return "text";
    if (item.sensitivity === "secret") return "text";
    if (item.media && item.media.kind) return item.media.kind;
    if (item.kind === "image" || item.kind === "audio" || item.kind === "video") return item.kind;
    return "text";
  }

  function buildMediaUrl(baseUrl, item, wantThumb) {
    if (!baseUrl || !item || !item.media || !item.media.url) return "";
    var brainId = (FG.api && FG.api.getActiveBrain) ? FG.api.getActiveBrain() : "core";
    var sep = item.media.url.indexOf("?") >= 0 ? "&" : "?";
    return baseUrl + item.media.url + sep + (wantThumb ? "thumb=1&" : "") + "brain=" + encodeURIComponent(brainId);
  }

  function drawRoundedCard(ctx, w, h, borderCol) {
    ctx.clearRect(0, 0, w, h);
    ctx.fillStyle = "rgba(7, 13, 28, 0.94)";
    ctx.strokeStyle = borderCol || "#facc15";
    ctx.lineWidth = 5;
    ctx.beginPath();
    ctx.roundRect(8, 8, w - 16, h - 16, 28);
    ctx.fill();
    ctx.stroke();
  }

  function drawTextCardCanvas(cvs, stop) {
    var ctx = cvs.getContext("2d");
    var w = cvs.width, h = cvs.height;
    var it = stop.item;
    var secret = it.sensitivity === "secret";
    var regInfo = (FG.REGIONS && FG.REGIONS[it.brain_region]) || { label: it.brain_region || "memory", color: "#38bdf8" };
    var accent = stop.rank === 0 ? "#fde047" : (regInfo.color || "#38bdf8");
    drawRoundedCard(ctx, w, h, accent);

    ctx.fillStyle = accent;
    ctx.fillRect(36, 28, w - 72, 6);

    ctx.fillStyle = accent;
    ctx.font = "bold 24px sans-serif";
    ctx.textAlign = "left";
    ctx.textBaseline = "top";
    var badge = "RANK #" + (stop.rank + 1) + "  ·  " + String(regInfo.label || "").toUpperCase() + "  ·  " + String(it.kind || "memory").toUpperCase();
    ctx.fillText(badge.slice(0, 58), 38, 48);

    ctx.fillStyle = "#f8fafc";
    ctx.font = "bold 38px sans-serif";
    var rawTitle = secret ? "[secret]" : (it.title || ("Memory #" + it.id));
    var titleLines = wrapLines(ctx, rawTitle, w - 76, 2);
    var y = 94;
    for (var ti = 0; ti < titleLines.length; ti++) {
      ctx.fillText(titleLines[ti], 38, y);
      y += 48;
    }

    ctx.fillStyle = "#cbd5e1";
    ctx.font = "28px sans-serif";
    var rawBody = secret ? "[secret — content hidden]" : (FG.redactText ? FG.redactText(it.text || it.snippet || "") : (it.text || it.snippet || ""));
    var bodyLines = wrapLines(ctx, rawBody || "(no content)", w - 76, 6);
    y += 14;
    for (var bi = 0; bi < bodyLines.length; bi++) {
      ctx.fillText(bodyLines[bi], 38, y);
      y += 40;
    }

    ctx.fillStyle = "rgba(15, 23, 42, 0.92)";
    ctx.beginPath();
    ctx.roundRect(34, h - 78, w - 68, 48, 12);
    ctx.fill();
    ctx.fillStyle = "#94a3b8";
    ctx.font = "bold 22px sans-serif";
    var regionNames = (stop.interns || []).map(function (k) {
      return (INTERN_META[k] && INTERN_META[k].label) ? INTERN_META[k].label : k;
    });
    var internLabel = regionNames.length ? ("Signaled by: " + regionNames.join(", ")) : "PFC pick";
    var scoreVal = stop.score && stop.score.final_score != null ? (" · Score " + Number(stop.score.final_score).toFixed(3)) : "";
    var trustPct = Math.round((it.trust_score != null ? it.trust_score : 1) * 100);
    ctx.fillText(internLabel + scoreVal + " · Trust " + trustPct + "%", 48, h - 65, w - 96);
  }

  function drawAudioCardCanvas(cvs, stop, freqData, volFrac) {
    var ctx = cvs.getContext("2d");
    var w = cvs.width, h = cvs.height;
    var it = stop.item;
    var accent = "#fb923c";
    drawRoundedCard(ctx, w, h, accent);

    ctx.fillStyle = accent;
    ctx.font = "bold 24px sans-serif";
    ctx.textAlign = "left";
    ctx.textBaseline = "top";
    ctx.fillText("🎵  SPATIAL AUDIO  ·  RANK #" + (stop.rank + 1) + "  ·  " + String(it.brain_region || "temporal").toUpperCase(), 38, 38);

    ctx.fillStyle = "#f8fafc";
    ctx.font = "bold 36px sans-serif";
    ctx.fillText(String(it.title || ("Audio #" + it.id)).slice(0, 44), 38, 82);

    var pct = Math.round(clamp(volFrac || 0, 0, 1) * 100);
    ctx.fillStyle = pct > 5 ? "rgba(251, 146, 60, 0.25)" : "rgba(148, 163, 184, 0.16)";
    ctx.beginPath();
    ctx.roundRect(w - 190, 32, 150, 44, 14);
    ctx.fill();
    ctx.fillStyle = pct > 5 ? "#fdba74" : "#94a3b8";
    ctx.font = "bold 24px sans-serif";
    ctx.textAlign = "center";
    ctx.fillText("VOL " + pct + "%", w - 115, 42);
    ctx.textAlign = "left";

    var barAreaX = 42, barAreaY = 152, barAreaW = w - 84, barAreaH = 200;
    ctx.fillStyle = "rgba(15, 23, 42, 0.80)";
    ctx.beginPath();
    ctx.roundRect(barAreaX, barAreaY, barAreaW, barAreaH, 18);
    ctx.fill();

    var bars = 24;
    var stepW = (barAreaW - 36) / bars;
    var tNow = performance.now() * 0.004;
    for (var b = 0; b < bars; b++) {
      var raw = 0;
      if (freqData && freqData.length) {
        var idx = Math.min(freqData.length - 1, Math.floor((b / bars) * freqData.length * 0.65));
        raw = freqData[idx] / 255.0;
      } else {
        raw = (0.25 + 0.55 * Math.abs(Math.sin(tNow + b * 0.42))) * clamp(volFrac * 1.4, 0.15, 1.0);
      }
      var bh = Math.max(10, raw * (barAreaH - 34));
      var bx = barAreaX + 18 + b * stepW;
      var by = barAreaY + barAreaH - 16 - bh;
      var grad = ctx.createLinearGradient(0, by, 0, barAreaY + barAreaH - 16);
      grad.addColorStop(0, "#fde047");
      grad.addColorStop(0.5, accent);
      grad.addColorStop(1, "#38bdf8");
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.roundRect(bx, by, Math.max(8, stepW - 6), bh, 5);
      ctx.fill();
    }

    ctx.fillStyle = "#cbd5e1";
    ctx.font = "26px sans-serif";
    var rawBody = FG.redactText ? FG.redactText(it.text || it.snippet || "") : (it.text || it.snippet || "");
    var lines = wrapLines(ctx, rawBody || "Audio memory", w - 84, 3);
    var y = 380;
    for (var li = 0; li < lines.length; li++) {
      ctx.fillText(lines[li], 42, y);
      y += 38;
    }
  }

  function drawMediaCaptionCanvas(cvs, stop, icon, kindLabel, volFrac) {
    var ctx = cvs.getContext("2d");
    var it = stop.item;
    var accent = stop.rank === 0 ? "#fde047" : "#2dd4bf";
    ctx.clearRect(0, 0, cvs.width, cvs.height);
    ctx.fillStyle = "rgba(7, 13, 28, 0.92)";
    ctx.strokeStyle = accent;
    ctx.lineWidth = 5;
    ctx.beginPath();
    ctx.roundRect(6, 6, cvs.width - 12, cvs.height - 12, 22);
    ctx.fill();
    ctx.stroke();

    ctx.fillStyle = accent;
    ctx.font = "bold 24px sans-serif";
    ctx.textAlign = "left";
    ctx.textBaseline = "middle";
    ctx.fillText(icon + "  " + kindLabel + "  ·  RANK #" + (stop.rank + 1), 30, 42);

    if (typeof volFrac === "number") {
      ctx.fillStyle = volFrac > 0.05 ? "#fde047" : "#94a3b8";
      ctx.textAlign = "right";
      ctx.fillText("VOL " + Math.round(clamp(volFrac, 0, 1) * 100) + "%", cvs.width - 30, 42);
      ctx.textAlign = "left";
    }

    ctx.fillStyle = "#f8fafc";
    ctx.font = "bold 30px sans-serif";
    ctx.fillText(String(it.title || ("Memory #" + it.id)).slice(0, 44), 30, 90);
  }

  function drawDemoDiagramCanvas(cvs, stop) {
    var ctx = cvs.getContext("2d");
    ctx.fillStyle = "#081229";
    ctx.fillRect(0, 0, cvs.width, cvs.height);
    ctx.strokeStyle = "rgba(45, 212, 191, 0.25)";
    ctx.lineWidth = 1.5;
    for (var gx = 32; gx < cvs.width; gx += 48) {
      ctx.beginPath(); ctx.moveTo(gx, 0); ctx.lineTo(gx, cvs.height); ctx.stroke();
    }
    for (var gy = 32; gy < cvs.height; gy += 48) {
      ctx.beginPath(); ctx.moveTo(0, gy); ctx.lineTo(cvs.width, gy); ctx.stroke();
    }
    var cx = cvs.width / 2, cy = cvs.height / 2;
    var nodes = [
      [cx, cy - 115, "#e2e8f0", "Prefrontal Cortex"],
      [cx - 210, cy + 50, "#60a5fa", "Neocortex"],
      [cx - 75, cy + 95, "#2dd4bf", "Occipital Lobe"],
      [cx + 75, cy + 95, "#a855f7", "Hippocampus"],
      [cx + 210, cy + 50, "#34d399", "Corpus Callosum"],
    ];
    ctx.strokeStyle = "#38bdf8";
    ctx.lineWidth = 3;
    for (var i = 1; i < nodes.length; i++) {
      ctx.beginPath();
      ctx.moveTo(nodes[0][0], nodes[0][1]);
      ctx.lineTo(nodes[i][0], nodes[i][1]);
      ctx.stroke();
    }
    for (var j = 0; j < nodes.length; j++) {
      ctx.fillStyle = nodes[j][2];
      ctx.beginPath(); ctx.arc(nodes[j][0], nodes[j][1], 22, 0, Math.PI * 2); ctx.fill();
      ctx.fillStyle = "#f8fafc";
      ctx.font = "bold 16px sans-serif";
      ctx.textAlign = "center";
      ctx.fillText(nodes[j][3], nodes[j][0], nodes[j][1] + 42);
    }
    ctx.fillStyle = "#94a3b8";
    ctx.font = "16px sans-serif";
    ctx.textAlign = "left";
    ctx.fillText((stop.item && stop.item.title) || "Architecture Diagram", 20, cvs.height - 22);
  }

  function drawDemoVideoFrame(cvs, stop, timeSec) {
    var ctx = cvs.getContext("2d");
    var w = cvs.width, h = cvs.height;
    ctx.fillStyle = "#04091a";
    ctx.fillRect(0, 0, w, h);

    for (var wave = 0; wave < 4; wave++) {
      ctx.strokeStyle = wave % 2 === 0 ? "rgba(56, 189, 248, 0.55)" : "rgba(168, 85, 247, 0.55)";
      ctx.lineWidth = 3;
      ctx.beginPath();
      for (var x = 0; x <= w; x += 16) {
        var y = h * 0.5 + Math.sin(x * 0.018 + timeSec * (2.2 + wave * 0.6) + wave) * (34 + wave * 14);
        if (x === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.stroke();
    }

    for (var k = 0; k < 6; k++) {
      var ang = timeSec * 1.3 + k * (Math.PI / 3);
      var nx = w * 0.5 + Math.cos(ang) * 145;
      var ny = h * 0.5 + Math.sin(ang * 1.4) * 72;
      ctx.fillStyle = k % 2 === 0 ? "#2dd4bf" : "#facc15";
      ctx.beginPath(); ctx.arc(nx, ny, 10 + 3 * Math.sin(timeSec * 4 + k), 0, Math.PI * 2); ctx.fill();
    }

    ctx.fillStyle = "rgba(244, 63, 94, 0.9)";
    ctx.beginPath(); ctx.arc(28, 28, 8, 0, Math.PI * 2); ctx.fill();
    ctx.fillStyle = "#f8fafc";
    ctx.font = "bold 18px sans-serif";
    ctx.fillText("LIVE NEURAL REPLAY · " + String((stop.item && stop.item.title) || "Clip").slice(0, 28), 46, 34);
  }

  function orderNodesFromAnchor(list, anchorPos) {
    if (list.length <= 1) return list.slice();
    var remaining = list.slice();
    var ordered = [];
    var curPos = anchorPos || remaining[0].pos;
    while (remaining.length) {
      var bestIdx = 0;
      var bestD = Infinity;
      for (var i = 0; i < remaining.length; i++) {
        var d = curPos.distanceToSquared(remaining[i].pos);
        if (d < bestD) { bestD = d; bestIdx = i; }
      }
      var picked = remaining.splice(bestIdx, 1)[0];
      ordered.push(picked);
      curPos = picked.pos;
    }
    return ordered;
  }

  function computeParallelTransportFrames(curve, sampleCount) {
    var frames = [];
    var upRef = new THREE.Vector3(0, 1, 0);
    var altRef = new THREE.Vector3(1, 0, 0);
    var T0 = curve.getTangentAt(0).normalize();
    var ref = Math.abs(T0.dot(upRef)) < 0.9 ? upRef : altRef;
    var N = new THREE.Vector3().crossVectors(ref, T0).normalize();
    var B = new THREE.Vector3().crossVectors(T0, N).normalize();

    for (var s = 0; s <= sampleCount; s++) {
      var u = s / sampleCount;
      var pt = curve.getPointAt(u);
      var T = curve.getTangentAt(u).normalize();
      if (s > 0) {
        N = N.clone().addScaledVector(T, -N.dot(T));
        if (N.lengthSq() < 0.0001) {
          var fb = Math.abs(T.dot(upRef)) < 0.9 ? upRef : altRef;
          N.crossVectors(fb, T);
        }
        N.normalize();
        B = new THREE.Vector3().crossVectors(T, N).normalize();
      }
      frames.push({ u: u, pos: pt, T: T, N: N.clone(), B: B.clone() });
    }
    return frames;
  }

  function frameAtU(frames, u) {
    if (!frames || !frames.length) return null;
    var idx = clamp(Math.round(u * (frames.length - 1)), 0, frames.length - 1);
    return frames[idx];
  }

  FG.retrace = {
    create: function (brain, callbacks) {
      callbacks = callbacks || {};
      var ctx = brain.getRetraceContext();
      var renderer = ctx.renderer;
      var camera = ctx.camera;
      var worldGroup = ctx.worldGroup;
      var retraceGroup = ctx.retraceGroup;

      var state = {
        trace: null,
        stops: [],
        flaggedNodes: [],
        internSummary: [],
        showInternLines: true,
        curve: null,
        curveFrames: [],
        playing: false,
        progress: 0.0,
        speed: 0.5,
        cameraMode: "ride", // "ride" | "orbit"
        muted: false,
        loop: false,
        volume: 0.85,
        activeStopIdx: -1,
        lookYawOffset: 0,
        lookPitchOffset: 0,
        rideBackoff: 1.4,
        panOffset: new THREE.Vector3(0, 0, 0),
        recentering: false,
        currentPaceMul: 1.0,
      };

      var ribbonMesh = null;
      var ribbonMat = null;
      var internLineGroup = null;
      var travelerGroup = null;
      var previewEntries = [];
      var disposables = [];

      // Lazy Web Audio API context & spatial listener
      var audioCtx = null;
      var masterGain = null;
      var audioEntries = [];

      // Smooth flight state (zero snap & generous clearance off the ribbon)
      var camSmoothPos = new THREE.Vector3();
      var camSmoothQuat = new THREE.Quaternion();
      var camSmoothTarget = new THREE.Vector3();
      var rideEntryBlend = 0.0;
      var rideStartCamPos = new THREE.Vector3();
      var rideStartCamQuat = new THREE.Quaternion();
      var desiredCamPos = new THREE.Vector3();
      var desiredLookQuat = new THREE.Quaternion();
      var baseLookQuat = new THREE.Quaternion();
      var qYaw = new THREE.Quaternion();
      var qPitch = new THREE.Quaternion();
      var lookMat = new THREE.Matrix4();
      var vPanRight = new THREE.Vector3();
      var vPanUp = new THREE.Vector3();
      var vRightAxis = new THREE.Vector3(1, 0, 0);

      // Scratch vectors for zero-alloc per-frame math
      var vHeadWorld = new THREE.Vector3();
      var qHeadWorld = new THREE.Quaternion();
      var vCamWorld = new THREE.Vector3();
      var vCamLocal = new THREE.Vector3();
      var vUpLocal = new THREE.Vector3();
      var invWorldMat = new THREE.Matrix4();
      var invWorldQuat = new THREE.Quaternion();
      var vFwdWorld = new THREE.Vector3();
      var vUpWorld = new THREE.Vector3();
      var vRidePos = new THREE.Vector3();
      var vRideAhead = new THREE.Vector3();
      var vStopWorld = new THREE.Vector3();
      var vUpAxis = new THREE.Vector3(0, 1, 0);

      function ensureAudio() {
        if (state.muted) return null;
        var AC = window.AudioContext || window.webkitAudioContext;
        if (!AC) return null;
        if (!audioCtx) {
          audioCtx = new AC();
          masterGain = audioCtx.createGain();
          masterGain.gain.value = state.muted ? 0.0 : state.volume;
          masterGain.connect(audioCtx.destination);
        }
        if (audioCtx.state === "suspended") {
          audioCtx.resume().catch(function () {});
        }
        return audioCtx;
      }

      function emitChange() {
        if (callbacks.onStateChange) callbacks.onStateChange(api.getStatus());
        var vr = ctx.getVrController ? ctx.getVrController() : null;
        if (vr && vr.syncRetraceDock) vr.syncRetraceDock();
      }

      function cleanupPathObjects() {
        for (var ai = 0; ai < audioEntries.length; ai++) {
          var ae = audioEntries[ai];
          try {
            if (ae.mediaEl) { ae.mediaEl.pause(); ae.mediaEl.src = ""; }
            if (ae.osc) { ae.osc.stop(); ae.osc.disconnect(); }
            if (ae.osc2) { ae.osc2.stop(); ae.osc2.disconnect(); }
            if (ae.gain) ae.gain.disconnect();
            if (ae.panner) ae.panner.disconnect();
            if (ae.analyser) ae.analyser.disconnect();
            if (ae.source) ae.source.disconnect();
          } catch (_) {}
        }
        audioEntries = [];
        previewEntries = [];

        while (retraceGroup.children.length) {
          retraceGroup.remove(retraceGroup.children[0]);
        }
        for (var di = 0; di < disposables.length; di++) {
          try { disposables[di].dispose(); } catch (_) {}
        }
        disposables = [];
        ribbonMesh = null;
        ribbonMat = null;
        internLineGroup = null;
        travelerGroup = null;
        if (ctx.clearRetraceGlows) ctx.clearRetraceGlows();
      }

      function attachSpatialMedia(stop, mediaKind, baseUrl) {
        var url = buildMediaUrl(baseUrl, stop.item, false);
        var entry = {
          stop: stop,
          kind: mediaKind,
          mediaEl: null,
          source: null,
          analyser: null,
          freqData: null,
          gain: null,
          panner: null,
          osc: null,
          osc2: null,
          isDemoSynth: false,
          currentVol: 0,
          useDirectVol: false,
          connected: false,
        };

        if ((mediaKind === "audio" || mediaKind === "video") && url) {
          var el = document.createElement(mediaKind);
          el.crossOrigin = "anonymous";
          el.loop = true;
          el.preload = "auto";
          if (mediaKind === "video") {
            el.playsInline = true;
            el.muted = false;
          }
          el.src = url;
          entry.mediaEl = el;
        } else if (!url && (mediaKind === "audio" || mediaKind === "video")) {
          entry.isDemoSynth = true;
        }

        audioEntries.push(entry);
        return entry;
      }

      function wireAudioEntryNodes(entry) {
        if (entry.connected || state.muted) return;
        var ac = ensureAudio();
        if (!ac || !masterGain) return;
        try {
          var panner = ac.createPanner();
          panner.panningModel = "HRTF";
          panner.distanceModel = "inverse";
          panner.refDistance = Math.max(1.2, ctx.getScale() * 0.25);
          panner.maxDistance = Math.max(24.0, ctx.getScale() * 4.0);
          panner.rolloffFactor = 1.65;

          var gain = ac.createGain();
          gain.gain.value = 0.0;

          var analyser = ac.createAnalyser();
          analyser.fftSize = 64;
          var freqData = new Uint8Array(analyser.frequencyBinCount);

          if (entry.mediaEl) {
            var srcNode = ac.createMediaElementSource(entry.mediaEl);
            srcNode.connect(analyser);
            analyser.connect(gain);
            gain.connect(panner);
            panner.connect(masterGain);
            entry.source = srcNode;
          } else if (entry.isDemoSynth) {
            var osc = ac.createOscillator();
            var osc2 = ac.createOscillator();
            var filt = ac.createBiquadFilter();
            filt.type = "lowpass";
            filt.frequency.value = entry.kind === "audio" ? 680 : 520;
            osc.type = "sine";
            osc2.type = "triangle";
            var baseFreq = entry.kind === "audio" ? 220 : 164.81;
            osc.frequency.value = baseFreq;
            osc2.frequency.value = baseFreq * 1.498;
            osc.connect(filt);
            osc2.connect(filt);
            filt.connect(analyser);
            analyser.connect(gain);
            gain.connect(panner);
            panner.connect(masterGain);
            osc.start();
            osc2.start();
            entry.osc = osc;
            entry.osc2 = osc2;
          }

          entry.analyser = analyser;
          entry.freqData = freqData;
          entry.gain = gain;
          entry.panner = panner;
          entry.connected = true;
        } catch (_) {
          entry.useDirectVol = true;
          entry.connected = true;
        }
      }

      /* Build 1 static tether in retraceGroup + 1 billboarded cardGroup on -N side (opposite camera corridor). */
      function buildStopPreview(stop, idx, scale, baseUrl, cardOffsetDir) {
        var mediaKind = mediaKindOf(stop.item);
        var accent = stop.rank === 0 ? "#fde047" : (stop.color || "#38bdf8");

        var offsetVec = cardOffsetDir.clone().multiplyScalar(Math.max(1.25, scale * 0.24));
        offsetVec.y += Math.max(0.26, scale * 0.05) * ((idx % 2 === 0) ? 1.0 : 0.45);
        var cardAnchorPos = stop.pos.clone().add(offsetVec);

        var tetherGeo = new THREE.BufferGeometry().setFromPoints([
          stop.pos.clone(),
          cardAnchorPos.clone(),
        ]);
        var tetherMat = new THREE.LineBasicMaterial({
          color: new THREE.Color(accent),
          transparent: true,
          opacity: 0.55,
        });
        var tether = new THREE.Line(tetherGeo, tetherMat);
        tether.visible = false;
        retraceGroup.add(tether);
        disposables.push(tetherGeo, tetherMat);

        var cardGroup = new THREE.Group();
        cardGroup.position.copy(cardAnchorPos);

        var cardW = Math.max(2.15, scale * 0.36);
        var cardH = cardW * 0.57;
        var audioEntry = attachSpatialMedia(stop, mediaKind, baseUrl);
        var dynamicDraw = null;
        var baseMaterials = [tetherMat];

        if (mediaKind === "image") {
          var capCvs = document.createElement("canvas");
          capCvs.width = 1024; capCvs.height = 128;
          drawMediaCaptionCanvas(capCvs, stop, "🖼", "IMAGE MEMORY", null);
          var capTex = new THREE.CanvasTexture(capCvs);
          var capGeo = new THREE.PlaneGeometry(cardW, cardW * 0.13);
          var capMat = new THREE.MeshBasicMaterial({ map: capTex, transparent: true, opacity: 0.98, side: THREE.DoubleSide, depthWrite: false });
          var capMesh = new THREE.Mesh(capGeo, capMat);
          capMesh.position.set(0, cardH * 0.54, 0.01);
          cardGroup.add(capMesh);
          disposables.push(capTex, capGeo, capMat);
          baseMaterials.push(capMat);

          var imgGeo = new THREE.PlaneGeometry(cardW, cardH * 0.86);
          var imgMat = new THREE.MeshBasicMaterial({ color: 0xffffff, transparent: true, opacity: 0.98, side: THREE.DoubleSide, depthWrite: false });
          var imgMesh = new THREE.Mesh(imgGeo, imgMat);
          imgMesh.position.set(0, -cardH * 0.06, 0.01);
          cardGroup.add(imgMesh);
          disposables.push(imgGeo, imgMat);
          baseMaterials.push(imgMat);

          var imgUrl = buildMediaUrl(baseUrl, stop.item, false);
          if (imgUrl) {
            var loader = new THREE.TextureLoader();
            loader.setCrossOrigin("anonymous");
            loader.load(
              imgUrl,
              function (tex) {
                if (tex.image && tex.image.width && tex.image.height) {
                  var asp = tex.image.width / tex.image.height;
                  imgMesh.scale.set(1, clamp(1 / asp / 0.57, 0.45, 1.35), 1);
                }
                imgMat.map = tex;
                imgMat.needsUpdate = true;
                disposables.push(tex);
              },
              undefined,
              function () {
                var thumbUrl = buildMediaUrl(baseUrl, stop.item, true);
                if (thumbUrl) {
                  loader.load(thumbUrl, function (t2) {
                    imgMat.map = t2;
                    imgMat.needsUpdate = true;
                    disposables.push(t2);
                  });
                }
              }
            );
          } else {
            var dCvs = document.createElement("canvas");
            dCvs.width = 640; dCvs.height = 380;
            drawDemoDiagramCanvas(dCvs, stop);
            var dTex = new THREE.CanvasTexture(dCvs);
            imgMat.map = dTex;
            imgMat.needsUpdate = true;
            disposables.push(dTex);
          }
        } else if (mediaKind === "video") {
          var vCapCvs = document.createElement("canvas");
          vCapCvs.width = 1024; vCapCvs.height = 128;
          drawMediaCaptionCanvas(vCapCvs, stop, "🎬", "VIDEO MEMORY", 0);
          var vCapTex = new THREE.CanvasTexture(vCapCvs);
          var vCapGeo = new THREE.PlaneGeometry(cardW, cardW * 0.13);
          var vCapMat = new THREE.MeshBasicMaterial({ map: vCapTex, transparent: true, opacity: 0.98, side: THREE.DoubleSide, depthWrite: false });
          var vCapMesh = new THREE.Mesh(vCapGeo, vCapMat);
          vCapMesh.position.set(0, cardH * 0.54, 0.01);
          cardGroup.add(vCapMesh);
          disposables.push(vCapTex, vCapGeo, vCapMat);
          baseMaterials.push(vCapMat);

          var vidTex;
          var demoVidCvs = null;
          if (audioEntry && audioEntry.mediaEl) {
            vidTex = new THREE.VideoTexture(audioEntry.mediaEl);
            vidTex.minFilter = THREE.LinearFilter;
            vidTex.magFilter = THREE.LinearFilter;
          } else {
            demoVidCvs = document.createElement("canvas");
            demoVidCvs.width = 640; demoVidCvs.height = 360;
            drawDemoVideoFrame(demoVidCvs, stop, 0);
            vidTex = new THREE.CanvasTexture(demoVidCvs);
          }
          var vidGeo = new THREE.PlaneGeometry(cardW, cardH * 0.86);
          var vidMat = new THREE.MeshBasicMaterial({ map: vidTex, transparent: true, opacity: 0.98, side: THREE.DoubleSide, depthWrite: false });
          var vidMesh = new THREE.Mesh(vidGeo, vidMat);
          vidMesh.position.set(0, -cardH * 0.06, 0.01);
          cardGroup.add(vidMesh);
          disposables.push(vidTex, vidGeo, vidMat);
          baseMaterials.push(vidMat);

          dynamicDraw = function (volFrac, elapsedSec) {
            drawMediaCaptionCanvas(vCapCvs, stop, "🎬", "VIDEO MEMORY", volFrac);
            vCapTex.needsUpdate = true;
            if (demoVidCvs) {
              drawDemoVideoFrame(demoVidCvs, stop, elapsedSec);
              vidTex.needsUpdate = true;
            }
          };
        } else if (mediaKind === "audio") {
          var aCvs = document.createElement("canvas");
          aCvs.width = 1024; aCvs.height = 580;
          drawAudioCardCanvas(aCvs, stop, null, 0);
          var aTex = new THREE.CanvasTexture(aCvs);
          var aGeo = new THREE.PlaneGeometry(cardW, cardH);
          var aMat = new THREE.MeshBasicMaterial({ map: aTex, transparent: true, opacity: 0.98, side: THREE.DoubleSide, depthWrite: false });
          cardGroup.add(new THREE.Mesh(aGeo, aMat));
          disposables.push(aTex, aGeo, aMat);
          baseMaterials.push(aMat);

          dynamicDraw = function (volFrac) {
            var freq = null;
            if (audioEntry && audioEntry.analyser && audioEntry.freqData) {
              audioEntry.analyser.getByteFrequencyData(audioEntry.freqData);
              freq = audioEntry.freqData;
            }
            drawAudioCardCanvas(aCvs, stop, freq, volFrac);
            aTex.needsUpdate = true;
          };
        } else {
          var tCvs = document.createElement("canvas");
          tCvs.width = 1024; tCvs.height = 580;
          drawTextCardCanvas(tCvs, stop);
          var tTex = new THREE.CanvasTexture(tCvs);
          var tGeo = new THREE.PlaneGeometry(cardW, cardH);
          var tMat = new THREE.MeshBasicMaterial({ map: tTex, transparent: true, opacity: 0.98, side: THREE.DoubleSide, depthWrite: false });
          cardGroup.add(new THREE.Mesh(tGeo, tMat));
          disposables.push(tTex, tGeo, tMat);
          baseMaterials.push(tMat);
        }

        cardGroup.visible = false;
        cardGroup.scale.setScalar(0.18);
        retraceGroup.add(cardGroup);

        previewEntries.push({
          stop: stop,
          cardGroup: cardGroup,
          tether: tether,
          materials: baseMaterials,
          audioEntry: audioEntry,
          dynamicDraw: dynamicDraw,
          lastDrawMs: 0,
          lastProx: 0,
        });
      }

      /* Build Lead Researcher's finalist stops (with true rank brightness) + thin intern flag lines. */
      function buildLeadAndInternScene(trace) {
        cleanupPathObjects();
        if (!trace) return;

        var scale = ctx.getScale();
        var scores = trace.scores || {};
        var internHits = trace.intern_hits || [];
        var internByNode = {};
        var internFlaggedMap = {};
        var internSummary = [];

        for (var i = 0; i < internHits.length; i++) {
          var ih = internHits[i];
          var meta = INTERN_META[ih.intern] || { label: ih.intern, color: ih.color || "#38bdf8" };
          var col = ih.color || meta.color;
          var nids = ih.node_ids || [];
          internSummary.push({ intern: ih.intern, label: meta.label, color: col, count: nids.length });
          for (var j = 0; j < nids.length; j++) {
            var nid = nids[j];
            if (!internByNode[nid]) internByNode[nid] = [];
            if (internByNode[nid].indexOf(ih.intern) < 0) internByNode[nid].push(ih.intern);
            if (!internFlaggedMap[nid]) {
              internFlaggedMap[nid] = { id: nid, color: col, count: 1 };
            } else {
              internFlaggedMap[nid].count += 1;
            }
          }
        }
        state.internSummary = internSummary;

        // 1. Lead Researcher Finalist stops (only what he actually picked & read)
        var selSeen = {};
        var finalists = [];
        var selIds = trace.selected_ids || [];
        for (var si = 0; si < selIds.length; si++) {
          var sn = ctx.getNodeById(selIds[si]);
          if (sn && !selSeen[sn.item.id]) {
            selSeen[sn.item.id] = true;
            finalists.push({ node: sn, rank: finalists.length });
          }
        }
        if (!finalists.length) {
          var conv = trace.convergence_ids || [];
          for (var ci = 0; ci < conv.length; ci++) {
            var cn = ctx.getNodeById(conv[ci]);
            if (cn && !selSeen[cn.item.id]) {
              selSeen[cn.item.id] = true;
              finalists.push({ node: cn, rank: finalists.length });
            }
          }
          for (var ii = 0; ii < internHits.length && finalists.length < 8; ii++) {
            var ids = internHits[ii].node_ids || [];
            for (var k = 0; k < ids.length && finalists.length < 8; k++) {
              var hn = ctx.getNodeById(ids[k]);
              if (hn && !selSeen[hn.item.id]) {
                selSeen[hn.item.id] = true;
                finalists.push({ node: hn, rank: finalists.length });
              }
            }
          }
        }

        // Compute rankBrightness (#1 brightest at 1.0 -> lower rank steps down to 0.44)
        var totalFin = finalists.length;
        var resAnchor = ctx.getLayoutMode() === "brain" && ctx.getTeamAnchor ? ctx.getTeamAnchor("researcher") : null;
        var stopObjs = finalists.map(function (f) {
          var id = f.node.item.id;
          var rFrac = totalFin <= 1 ? 0.0 : (f.rank / (totalFin - 1));
          var rankBrightness = 1.0 - 0.56 * rFrac;
          var regCol = (FG.REGIONS && FG.REGIONS[f.node.item.brain_region] && FG.REGIONS[f.node.item.brain_region].color) || "#38bdf8";
          return {
            rank: f.rank,
            index: f.rank,
            id: id,
            node: f.node,
            item: f.node.item,
            pos: f.node.pos.clone(),
            interns: internByNode[id] ? internByNode[id].slice() : [],
            color: f.rank === 0 ? "#fde047" : regCol,
            rankBrightness: rankBrightness,
            score: scores[id] || scores[String(id)] || scores[id % 1000000000] || scores[String(id % 1000000000)] || null,
          };
        });

        // Order finalists along spatial path starting from Lead Researcher for smooth flight (keep true rank!)
        var orderedStops = orderNodesFromAnchor(stopObjs, resAnchor);
        for (var oi = 0; oi < orderedStops.length; oi++) {
          orderedStops[oi].index = oi;
        }
        state.stops = orderedStops;

        // Collect non-finalist flagged nodes for subtle dim ember lighting
        state.flaggedNodes = [];
        Object.keys(internFlaggedMap).forEach(function (kId) {
          var idNum = Number(kId);
          if (selSeen[idNum]) return;
          var nd = ctx.getNodeById(idNum);
          if (!nd) return;
          var info = internFlaggedMap[kId];
          state.flaggedNodes.push({
            id: idNum,
            color: new THREE.Color(info.color),
            intensity: clamp(0.08 + (info.count - 1) * 0.05, 0.08, 0.22),
          });
        });

        // 2. Thin curved Intern lines connected to everything they flagged
        internLineGroup = new THREE.Group();
        internLineGroup.visible = state.showInternLines;
        retraceGroup.add(internLineGroup);

        for (var hi = 0; hi < internHits.length; hi++) {
          var hit = internHits[hi];
          var iMeta = INTERN_META[hit.intern] || { color: hit.color || "#38bdf8" };
          var iCol = hit.color || iMeta.color;
          var iAnchor = ctx.getLayoutMode() === "brain" && ctx.getTeamAnchor ? ctx.getTeamAnchor(hit.intern) : null;
          if (!iAnchor) continue;
          var iMat = createInternThinLineMaterial(iCol, 0.26);
          disposables.push(iMat);

          var hitIds = hit.node_ids || [];
          for (var ni = 0; ni < hitIds.length; ni++) {
            var ndH = ctx.getNodeById(hitIds[ni]);
            if (!ndH) continue;
            var mid = iAnchor.clone().lerp(ndH.pos, 0.5);
            mid.y += Math.max(0.25, iAnchor.distanceTo(ndH.pos) * 0.08);
            var bCurve = new THREE.QuadraticBezierCurve3(iAnchor, mid, ndH.pos);
            var lGeo = new THREE.BufferGeometry().setFromPoints(bCurve.getPoints(18));
            internLineGroup.add(new THREE.Line(lGeo, iMat));
            disposables.push(lGeo);
          }
        }
        var spreadEdges = trace.spreading_edges || [];
        if (spreadEdges.length) {
          var sMat = createInternThinLineMaterial("#34d399", 0.20);
          disposables.push(sMat);
          for (var ei = 0; ei < spreadEdges.length; ei++) {
            var na = ctx.getNodeById(spreadEdges[ei][0]);
            var nb = ctx.getNodeById(spreadEdges[ei][1]);
            if (!na || !nb) continue;
            var smid = na.pos.clone().lerp(nb.pos, 0.5);
            smid.y += Math.max(0.18, na.pos.distanceTo(nb.pos) * 0.06);
            var sCurve = new THREE.QuadraticBezierCurve3(na.pos, smid, nb.pos);
            var sGeo = new THREE.BufferGeometry().setFromPoints(sCurve.getPoints(14));
            internLineGroup.add(new THREE.Line(sGeo, sMat));
            disposables.push(sGeo);
          }
        }

        if (!orderedStops.length) {
          state.curve = null;
          state.curveFrames = [];
          return;
        }

        // 3. Lead Researcher's single finalist spline
        var pts = [];
        if (resAnchor) pts.push(resAnchor.clone());
        for (var si2 = 0; si2 < orderedStops.length; si2++) {
          pts.push(orderedStops[si2].pos.clone());
        }
        if (pts.length === 1) {
          pts.push(pts[0].clone().add(new THREE.Vector3(scale * 0.35, scale * 0.12, scale * 0.28)));
        }

        var curve = new THREE.CatmullRomCurve3(pts, false, "centripetal", 0.5);
        state.curve = curve;
        var frames = computeParallelTransportFrames(curve, 320);
        state.curveFrames = frames;

        var baseUrl = callbacks.getBaseUrl ? callbacks.getBaseUrl() : "";
        for (var k = 0; k < orderedStops.length; k++) {
          var bestU = (k + 0.5) / orderedStops.length;
          var bestD = Infinity;
          var bestFrameIdx = 0;
          for (var sIdx = 0; sIdx < frames.length; sIdx++) {
            var d = frames[sIdx].pos.distanceToSquared(orderedStops[k].pos);
            if (d < bestD) { bestD = d; bestU = frames[sIdx].u; bestFrameIdx = sIdx; }
          }
          orderedStops[k].u = bestU;
          orderedStops[k].frameIdx = bestFrameIdx;
          var fr = frames[bestFrameIdx];
          var cardDir = fr ? fr.N.clone().multiplyScalar(-1.0) : new THREE.Vector3(1, 0, 0);
          buildStopPreview(orderedStops[k], k, scale, baseUrl, cardDir);
        }

        // Sleek Lead Researcher ribbon tube (never thick or blinding)
        var tubeGeo = new THREE.TubeGeometry(curve, 180, Math.max(0.028, scale * 0.0046), 8, false);
        ribbonMat = createRibbonMaterial("#facc15");
        ribbonMesh = new THREE.Mesh(tubeGeo, ribbonMat);
        retraceGroup.add(ribbonMesh);
        disposables.push(tubeGeo, ribbonMat);

        // Subtle Traveler Spark Orb (shown only in Orbit mode)
        travelerGroup = new THREE.Group();
        var orbGeo = new THREE.SphereGeometry(Math.max(0.09, scale * 0.015), 14, 12);
        var orbMat = new THREE.MeshBasicMaterial({ color: 0xfef08a, transparent: true, opacity: 0.92 });
        travelerGroup.add(new THREE.Mesh(orbGeo, orbMat));
        travelerGroup.position.copy(curve.getPointAt(clamp(state.progress, 0, 1)));
        retraceGroup.add(travelerGroup);
        disposables.push(orbGeo, orbMat);
      }

      function startDesktopTakeoffBlend() {
        rideEntryBlend = 0.0;
        rideStartCamPos.copy(camera.position);
        rideStartCamQuat.copy(camera.quaternion);
        camSmoothPos.copy(camera.position);
        camSmoothQuat.copy(camera.quaternion);
        state.currentPaceMul = 1.0;
      }

      function computeClearanceCameraPos(u) {
        var c = state.curve;
        if (!c) return null;
        var pt = c.getPointAt(clamp(u, 0, 1), vRidePos);
        var fr = frameAtU(state.curveFrames, u);
        var scale = ctx.getScale();
        var bo = clamp(state.rideBackoff || 1.4, 0.45, 4.5);
        var sideOffset = Math.max(1.10, scale * 0.18) * bo;
        var upOffset = Math.max(0.68, scale * 0.115) * bo;
        var backOffset = Math.max(0.45, scale * 0.08) * Math.max(0.0, bo - 0.65);
        var out = pt.clone();
        if (fr) {
          out.addScaledVector(fr.N, sideOffset);
          out.addScaledVector(fr.T, -backOffset);
        }
        out.addScaledVector(vUpAxis, upOffset);
        out.add(state.panOffset);
        return out;
      }

      var api = {
        loadTrace: function (trace, opts) {
          opts = opts || {};
          state.trace = trace || null;
          state.progress = 0.0;
          state.activeStopIdx = -1;
          state.lookYawOffset = 0;
          state.lookPitchOffset = 0;
          state.panOffset.set(0, 0, 0);
          state.recentering = false;
          state.currentPaceMul = 1.0;
          buildLeadAndInternScene(trace);
          if (opts.autoplay) {
            api.play();
          } else {
            emitChange();
          }
        },

        getInternSummary: function () { return state.internSummary.slice(); },
        getShowInternLines: function () { return state.showInternLines; },
        setShowInternLines: function (on) {
          state.showInternLines = !!on;
          if (internLineGroup) internLineGroup.visible = state.showInternLines;
          emitChange();
        },
        toggleInternLines: function () {
          api.setShowInternLines(!state.showInternLines);
          return state.showInternLines;
        },

        focusMemoryInTrace: function (trace, itemId, opts) {
          if (!trace) return;
          opts = opts || {};
          api.loadTrace(trace, { autoplay: false });
          var stopIdx = 0;
          for (var si = 0; si < state.stops.length; si++) {
            if (state.stops[si].id === itemId) { stopIdx = si; break; }
          }
          if (state.stops.length) api.jumpToStop(stopIdx);
          if (opts.autoplay) api.play();
        },

        play: function () {
          if (!state.trace || !state.curve) return;
          ensureAudio();
          if (state.progress >= 0.995) state.progress = 0.0;
          startDesktopTakeoffBlend();
          state.playing = true;
          emitChange();
        },

        pause: function () {
          state.playing = false;
          if (ctx.setCortexDimOverride) ctx.setCortexDimOverride(null);
          for (var i = 0; i < audioEntries.length; i++) {
            if (audioEntries[i].mediaEl && !audioEntries[i].mediaEl.paused) {
              audioEntries[i].mediaEl.pause();
            }
            if (audioEntries[i].gain && audioCtx) {
              audioEntries[i].gain.gain.setTargetAtTime(0, audioCtx.currentTime, 0.04);
            }
          }
          if (state.cameraMode === "ride" && !renderer.xr.isPresenting && ctx.syncOrbitFromCamera) {
            ctx.syncOrbitFromCamera(camSmoothTarget);
          }
          emitChange();
        },

        togglePlay: function () {
          if (state.playing) api.pause();
          else api.play();
        },

        stop: function () {
          var wasRiding = state.playing && state.cameraMode === "ride" && !renderer.xr.isPresenting;
          state.playing = false;
          state.progress = 0.0;
          state.activeStopIdx = -1;
          state.lookYawOffset = 0;
          state.lookPitchOffset = 0;
          state.panOffset.set(0, 0, 0);
          state.recentering = false;
          state.currentPaceMul = 1.0;
          if (ctx.setCortexDimOverride) ctx.setCortexDimOverride(null);
          for (var i = 0; i < audioEntries.length; i++) {
            if (audioEntries[i].mediaEl) {
              audioEntries[i].mediaEl.pause();
              try { audioEntries[i].mediaEl.currentTime = 0; } catch (_) {}
            }
            if (audioEntries[i].gain && audioCtx) {
              audioEntries[i].gain.gain.setTargetAtTime(0, audioCtx.currentTime, 0.04);
            }
          }
          if (wasRiding && ctx.syncOrbitFromCamera) {
            ctx.syncOrbitFromCamera(camSmoothTarget);
          }
          emitChange();
        },

        clear: function () {
          api.stop();
          state.trace = null;
          state.stops = [];
          state.flaggedNodes = [];
          state.internSummary = [];
          state.curve = null;
          state.curveFrames = [];
          cleanupPathObjects();
          emitChange();
        },

        seek: function (u) {
          state.progress = clamp(Number(u) || 0, 0.0, 1.0);
          emitChange();
        },

        jumpToStop: function (idx) {
          if (!state.stops.length) return;
          var i = clamp(idx, 0, state.stops.length - 1);
          var st = state.stops[i];
          state.progress = clamp((st.u || 0) - 0.022, 0.0, 1.0);
          state.activeStopIdx = i;
          if (callbacks.onStopReached) callbacks.onStopReached(st, i);
          emitChange();
        },

        setSpeed: function (s) {
          state.speed = clamp(Number(s) || 0.5, 0.05, 3.0);
          emitChange();
        },
        getSpeed: function () { return state.speed; },
        nudgeSpeed: function (deltaY) {
          api.setSpeed(state.speed * (deltaY < 0 ? 1.12 : 0.88));
        },

        getRideBackoff: function () { return state.rideBackoff; },
        setRideBackoff: function (v) {
          state.rideBackoff = clamp(Number(v) || 1.4, 0.45, 4.5);
          emitChange();
        },
        nudgeBackoff: function (deltaY) {
          api.setRideBackoff(state.rideBackoff * Math.exp(deltaY * 0.0012));
        },

        addPanOffset: function (dx, dy) {
          state.recentering = false;
          camera.updateMatrixWorld(true);
          vPanRight.setFromMatrixColumn(camera.matrixWorld, 0).normalize();
          vPanUp.setFromMatrixColumn(camera.matrixWorld, 1).normalize();
          var panScale = Math.max(0.01, ctx.getScale() * 0.003 * state.rideBackoff);
          state.panOffset.addScaledVector(vPanRight, -dx * panScale);
          state.panOffset.addScaledVector(vPanUp, dy * panScale);
          var maxPan = ctx.getScale() * 2.5;
          if (state.panOffset.length() > maxPan) state.panOffset.setLength(maxPan);
        },

        recenterViewOffset: function () {
          state.recentering = true;
        },

        setCameraMode: function (mode) {
          var next = mode === "orbit" ? "orbit" : "ride";
          if (state.cameraMode === "ride" && next === "orbit" && state.playing && !renderer.xr.isPresenting && ctx.syncOrbitFromCamera) {
            ctx.syncOrbitFromCamera(camSmoothTarget);
          }
          if (next === "ride" && state.playing) {
            startDesktopTakeoffBlend();
          }
          state.cameraMode = next;
          state.lookYawOffset = 0;
          state.lookPitchOffset = 0;
          state.panOffset.set(0, 0, 0);
          state.recentering = false;
          emitChange();
        },

        setMuted: function (m) {
          state.muted = !!m;
          if (masterGain && audioCtx) {
            masterGain.gain.setTargetAtTime(state.muted ? 0.0 : state.volume, audioCtx.currentTime, 0.04);
          }
          if (!state.muted) ensureAudio();
          emitChange();
        },

        setLoop: function (l) {
          state.loop = !!l;
          emitChange();
        },

        addLookOffset: function (dx, dy) {
          state.recentering = false;
          state.lookYawOffset -= dx * 0.0055;
          state.lookPitchOffset = clamp(state.lookPitchOffset - dy * 0.0055, -1.25, 1.25);
        },

        hasTrace: function () { return !!(state.trace && state.curve); },
        isPlaying: function () { return state.playing; },
        isDrivingDesktopCamera: function () {
          return !!(state.playing && state.cameraMode === "ride" && state.curve && !renderer.xr.isPresenting);
        },
        isVrRiding: function () {
          return !!(state.playing && state.curve && renderer.xr.isPresenting);
        },
        getRideLocalPosition: function () {
          return computeClearanceCameraPos(state.progress);
        },

        stepTrace: function (dir) {
          if (callbacks.onStepTrace) callbacks.onStepTrace(dir);
        },
        loadAndPlayLatest: function () {
          if (callbacks.onLoadLatest) callbacks.onLoadLatest(true);
        },

        onGraphRebuilt: function () {
          if (state.trace) buildLeadAndInternScene(state.trace);
        },
        onLayoutChanged: function () {
          if (state.trace) buildLeadAndInternScene(state.trace);
        },

        getStops: function () { return state.stops.slice(); },
        getStatus: function () {
          var st = (state.activeStopIdx >= 0 && state.stops[state.activeStopIdx]) ? state.stops[state.activeStopIdx] : null;
          return {
            hasTrace: !!(state.trace && state.curve),
            recallId: state.trace ? state.trace.recall_id : null,
            query: state.trace ? state.trace.query : "",
            showInternLines: state.showInternLines,
            paceMul: state.currentPaceMul,
            rideBackoff: state.rideBackoff,
            playing: state.playing,
            progress: state.progress,
            speed: state.speed,
            cameraMode: state.cameraMode,
            muted: state.muted,
            loop: state.loop,
            stopIndex: state.activeStopIdx,
            stopCount: state.stops.length,
            activeStop: st,
          };
        },

        update: function (dt, elapsed) {
          if (!state.curve || !state.stops.length) {
            if (ctx.setCortexDimOverride) ctx.setCortexDimOverride(null);
            return;
          }
          var stepDt = Math.min(0.05, dt || 0.016);
          var hideOverlay = api.isDrivingDesktopCamera() || api.isVrRiding();
          if (ctx.setCortexDimOverride) {
            ctx.setCortexDimOverride(hideOverlay ? 0.18 : null);
          }
          if (ctx.highlightTeamMember) {
            ctx.highlightTeamMember("researcher");
          }

          var pathPt = state.curve.getPointAt(clamp(state.progress, 0, 1), vRidePos);
          var scale = ctx.getScale();
          var actDist = Math.max(4.4, scale * 0.85);
          var peakDist = Math.max(1.1, scale * 0.22);

          // 1. Dynamic Warp-Between-Nodes / Linger-At-Memory Pacing
          var nearestIdx = -1, nearestDistSq = Infinity, maxNear = 0.0;
          for (var si = 0; si < state.stops.length; si++) {
            var st = state.stops[si];
            var dSq = pathPt.distanceToSquared(st.pos);
            if (dSq < nearestDistSq) { nearestDistSq = dSq; nearestIdx = si; }
            var d = Math.sqrt(dSq);
            var du = Math.abs(state.progress - (st.u || 0));
            var nearByU = 1.0 - smoothstep(0.045, 0.125, du);
            var nearByD = 1.0 - smoothstep(scale * 0.35, scale * 0.82, d);
            var near = Math.max(nearByU, nearByD);
            if (near > maxNear) maxNear = near;
          }

          // Between nodes (maxNear=0): 2.4x brisk cruise; Passing memory (maxNear=1): 0.22x slow inspection
          var targetPaceMul = 2.4 - (2.4 - 0.22) * maxNear;
          state.currentPaceMul += (targetPaceMul - state.currentPaceMul) * expAlpha(4.6, stepDt);

          if (state.playing) {
            var baseDuration = Math.max(10.0, state.stops.length * 4.0);
            state.progress += (stepDt * state.speed * state.currentPaceMul) / baseDuration;
            if (state.progress >= 1.0) {
              if (state.loop) {
                state.progress = 0.0;
                state.activeStopIdx = -1;
              } else {
                state.progress = 1.0;
                api.pause();
                return;
              }
            }
          }

          if (ribbonMat) {
            ribbonMat.uniforms.uTime.value = elapsed;
            ribbonMat.uniforms.uProgress.value = state.progress;
          }

          pathPt = state.curve.getPointAt(clamp(state.progress, 0, 1), vRidePos);
          if (travelerGroup) {
            travelerGroup.position.copy(pathPt);
            travelerGroup.visible = !api.isDrivingDesktopCamera() && !api.isVrRiding();
          }

          // 2. Rank-Based Neuron Brightness (dimmer for non-finalist flagged nodes; #1 brightest -> descending by rank)
          var glowObj = {};
          for (var fi = 0; fi < state.flaggedNodes.length; fi++) {
            var fn = state.flaggedNodes[fi];
            glowObj[fn.id] = {
              intensity: fn.intensity,
              color: fn.color,
              finalist: false,
            };
          }
          for (var ri = 0; ri < state.stops.length; ri++) {
            var fst = state.stops[ri];
            var df = pathPt.distanceTo(fst.pos);
            var proxLift = 1.0 - smoothstep(peakDist, actDist, df);
            var rGlow = clamp(fst.rankBrightness * 0.86 + proxLift * 0.22, 0.36, 1.0);
            glowObj[fst.id] = {
              intensity: rGlow,
              color: new THREE.Color(fst.color || "#38bdf8"),
              finalist: true,
            };
          }
          if (ctx.setRetraceGlows) ctx.setRetraceGlows(glowObj);

          if (nearestIdx !== state.activeStopIdx && nearestIdx >= 0) {
            if (nearestDistSq < Math.pow(Math.max(2.6, scale * 0.48), 2)) {
              state.activeStopIdx = nearestIdx;
              if (callbacks.onStopReached) callbacks.onStopReached(state.stops[nearestIdx], nearestIdx);
              emitChange();
            }
          }

          // 3. Guaranteed Clearance Flight Corridor (NEVER clips or blinds through the line!)
          if (api.isDrivingDesktopCamera()) {
            var camCorridorPt = computeClearanceCameraPos(state.progress) || pathPt;
            var lookU = clamp(state.progress + 0.065, 0, 1);
            var aheadPt = state.curve.getPointAt(lookU, vRideAhead);

            var targetPt = aheadPt.clone();
            if (nearestIdx >= 0) {
              var stopPos = state.stops[nearestIdx].pos;
              var proxBlend = 1.0 - smoothstep(Math.max(1.2, scale * 0.20), Math.max(3.8, scale * 0.68), pathPt.distanceTo(stopPos));
              if (proxBlend > 0.01) targetPt.lerp(stopPos, proxBlend * 0.48);
            }

            if (state.recentering) {
              var recAlpha = expAlpha(5.5, stepDt);
              state.lookYawOffset += (0 - state.lookYawOffset) * recAlpha;
              state.lookPitchOffset += (0 - state.lookPitchOffset) * recAlpha;
              state.panOffset.lerp(new THREE.Vector3(0, 0, 0), recAlpha);
              if (Math.abs(state.lookYawOffset) < 0.005 && Math.abs(state.lookPitchOffset) < 0.005 && state.panOffset.lengthSq() < 0.0005) {
                state.lookYawOffset = 0;
                state.lookPitchOffset = 0;
                state.panOffset.set(0, 0, 0);
                state.recentering = false;
              }
            }

            if (camSmoothTarget.lengthSq() < 0.0001) camSmoothTarget.copy(targetPt);
            camSmoothPos.lerp(camCorridorPt, expAlpha(4.8, stepDt));
            camSmoothTarget.lerp(targetPt.clone().add(state.panOffset), expAlpha(4.4, stepDt));

            desiredCamPos.copy(camSmoothPos);
            lookMat.lookAt(desiredCamPos, camSmoothTarget, vUpAxis);
            baseLookQuat.setFromRotationMatrix(lookMat);
            qYaw.setFromAxisAngle(vUpAxis, state.lookYawOffset);
            qPitch.setFromAxisAngle(vRightAxis, state.lookPitchOffset);
            desiredLookQuat.copy(qYaw).multiply(baseLookQuat).multiply(qPitch);
            camSmoothQuat.slerp(desiredLookQuat, expAlpha(6.5, stepDt));

            if (rideEntryBlend < 1.0) {
              rideEntryBlend = Math.min(1.0, rideEntryBlend + stepDt / 0.85);
              var easeIn = smoothstep(0.0, 1.0, rideEntryBlend);
              camera.position.copy(rideStartCamPos).lerp(desiredCamPos, easeIn);
              camera.quaternion.copy(rideStartCamQuat).slerp(camSmoothQuat, easeIn);
            } else {
              camera.position.copy(desiredCamPos);
              camera.quaternion.copy(camSmoothQuat);
            }
          }
        },

        /* Runs AFTER desktop camera & VR worldGroup updates + updateMatrixWorld(true) so cards ALWAYS face live camera with 0 lag. */
        syncBillboards: function (elapsed) {
          if (!state.curve || !previewEntries.length) return;
          var isXr = !!(renderer.xr && renderer.xr.isPresenting);

          if (isXr && renderer.xr.getCamera) {
            var xrCam = renderer.xr.getCamera();
            xrCam.getWorldPosition(vCamWorld);
            xrCam.getWorldQuaternion(qHeadWorld);
          } else {
            camera.getWorldPosition(vCamWorld);
            camera.getWorldQuaternion(qHeadWorld);
          }

          invWorldMat.copy(worldGroup.matrixWorld).invert();
          vCamLocal.copy(vCamWorld).applyMatrix4(invWorldMat);
          worldGroup.getWorldQuaternion(invWorldQuat).invert();
          vUpLocal.set(0, 1, 0).applyQuaternion(invWorldQuat).normalize();

          var ac = state.muted ? null : audioCtx;
          if (ac && ac.listener) {
            vFwdWorld.set(0, 0, -1).applyQuaternion(qHeadWorld).normalize();
            vUpWorld.set(0, 1, 0).applyQuaternion(qHeadWorld).normalize();
            var L = ac.listener;
            if (L.positionX) {
              L.positionX.value = vCamWorld.x;
              L.positionY.value = vCamWorld.y;
              L.positionZ.value = vCamWorld.z;
              L.forwardX.value = vFwdWorld.x;
              L.forwardY.value = vFwdWorld.y;
              L.forwardZ.value = vFwdWorld.z;
              L.upX.value = vUpWorld.x;
              L.upY.value = vUpWorld.y;
              L.upZ.value = vUpWorld.z;
            } else if (L.setPosition) {
              L.setPosition(vCamWorld.x, vCamWorld.y, vCamWorld.z);
              L.setOrientation(vFwdWorld.x, vFwdWorld.y, vFwdWorld.z, vUpWorld.x, vUpWorld.y, vUpWorld.z);
            }
          }

          var pathPt = state.curve.getPointAt(clamp(state.progress, 0, 1), vRidePos);
          var scale = ctx.getScale();
          var actDist = Math.max(4.6, scale * 0.90);
          var peakDist = Math.max(1.1, scale * 0.22);
          var refPos = isXr ? vCamLocal : pathPt;

          for (var i = 0; i < previewEntries.length; i++) {
            var pe = previewEntries[i];
            var ae = pe.audioEntry;
            var d = refPos.distanceTo(pe.stop.pos);
            var rawProx = 1.0 - smoothstep(peakDist, actDist, d);
            pe.lastProx += (rawProx - pe.lastProx) * 0.22;
            var prox = pe.lastProx;
            var targetVol = state.muted ? 0.0 : (Math.pow(prox, 1.45) * state.volume);

            var wantVisible = prox > 0.02;
            pe.cardGroup.visible = wantVisible;
            if (pe.tether) pe.tether.visible = wantVisible;

            if (wantVisible) {
              var cardScale = 0.22 + 0.78 * smoothstep(0.02, 0.50, prox);
              pe.cardGroup.scale.setScalar(cardScale);
              pe.cardGroup.up.copy(vUpLocal);
              pe.cardGroup.lookAt(vCamWorld);

              var alpha = clamp(0.18 + prox * 0.80, 0.0, 0.98);
              for (var mi = 0; mi < pe.materials.length; mi++) {
                pe.materials[mi].opacity = alpha;
              }
              if (pe.dynamicDraw && (performance.now() - pe.lastDrawMs > 45)) {
                pe.lastDrawMs = performance.now();
                pe.dynamicDraw(targetVol, elapsed);
              }
            }

            if (!ae) continue;
            ae.currentVol = targetVol;
            var shouldPlay = (state.playing || prox > 0.35) && prox > 0.04;
            if (shouldPlay && !ae.connected && !state.muted) {
              wireAudioEntryNodes(ae);
            }
            if (ae.panner) {
              vStopWorld.copy(pe.stop.pos).applyMatrix4(worldGroup.matrixWorld);
              if (ae.panner.positionX) {
                ae.panner.positionX.value = vStopWorld.x;
                ae.panner.positionY.value = vStopWorld.y;
                ae.panner.positionZ.value = vStopWorld.z;
              } else if (ae.panner.setPosition) {
                ae.panner.setPosition(vStopWorld.x, vStopWorld.y, vStopWorld.z);
              }
            }
            if (ae.gain && ac) {
              ae.gain.gain.setTargetAtTime(shouldPlay ? targetVol : 0.0, ac.currentTime, 0.06);
            }
            if (ae.mediaEl) {
              if (ae.useDirectVol) ae.mediaEl.volume = clamp(shouldPlay ? targetVol : 0.0, 0, 1);
              if (ae.mediaEl.playbackRate !== 1.0) ae.mediaEl.playbackRate = 1.0;
              if (shouldPlay && !state.muted) {
                if (ae.mediaEl.paused) ae.mediaEl.play().catch(function () {});
              } else if (!ae.mediaEl.paused) {
                ae.mediaEl.pause();
              }
            }
          }
        },
      };

      return api;
    },
  };
})();
