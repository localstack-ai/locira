/* Sculpted 3D Anatomical Living Brain, Biological Neurons, Translucent Axon Tubes & 8-Person Research Team. */
(function () {
  "use strict";
  var FG = (window.FG = window.FG || {});

  var REGIONS = {
    pfc:           { label: "Prefrontal Cortex", center: [0.0, 0.14, 0.80],   radii: [0.46, 0.33, 0.30], color: "#38bdf8" },
    hippocampus:   { label: "Hippocampus",       center: [0.0, -0.17, 0.04],  radii: [0.34, 0.20, 0.34], color: "#a855f7" },
    neocortex:     { label: "Neocortex",         center: [0.0, 0.40, -0.04],  radii: [0.76, 0.40, 0.84], color: "#3b82f6" },
    basal_ganglia: { label: "Basal Ganglia",     center: [0.0, -0.56, -0.70], radii: [0.40, 0.22, 0.28], color: "#facc15" },
    occipital:     { label: "Occipital Lobe",    center: [0.0, 0.02, -0.90],  radii: [0.42, 0.28, 0.24], color: "#2dd4bf" },
    temporal:      { label: "Temporal Lobe",     center: [0.0, -0.25, 0.16],  radii: [0.74, 0.22, 0.44], color: "#fb923c" },
    amygdala:      { label: "Amygdala",          center: [0.0, -0.23, 0.28],  radii: [0.24, 0.16, 0.20], color: "#f43f5e" },
  };
  FG.REGIONS = REGIONS;

  var EDGE_TYPES = {
    contradicts:                   { label: "Contradicts",       color: "#f43f5e", group: "collision" },
    collides_at_limit:             { label: "Edge-Case Clash",   color: "#f59e0b", group: "collision" },
    incompatible_parameterization: { label: "Apples vs Oranges", color: "#e879f9", group: "collision" },
    caveat_for:                    { label: "Important Catch",   color: "#c084fc", group: "collision" },
    supports:                      { label: "Backs It Up",       color: "#34d399", group: "link" },
    causal:                        { label: "Cause & Updates",   color: "#38bdf8", group: "link" },
    associative:                   { label: "Related Ideas",     color: "#94a3b8", group: "link" },
  };
  FG.EDGE_TYPES = EDGE_TYPES;

  function classifyEdgeRel(rel) {
    if (rel === "contradicts" || rel === "collides_at_limit" || rel === "incompatible_parameterization" || rel === "caveat_for") {
      return rel;
    }
    if (rel === "supports" || rel === "part_of" || rel === "depicts" || rel === "references_project") {
      return "supports";
    }
    if (rel === "fixes" || rel === "caused_by" || rel === "supersedes" || rel === "consolidated_from") {
      return "causal";
    }
    return "associative";
  }
  FG.classifyEdgeRel = classifyEdgeRel;

  var TEAM_SPECS = [
    { key: "researcher", role: "Prefrontal Cortex", sub: "Executive Synthesis", color: "#38bdf8", unitPos: [0.00, 1.18, 1.46],   targetRegion: "pfc",           desc: "Coordinates the 7 cortical and subcortical brain regions, reranks candidate memories, and builds the final brief." },
    { key: "permanent",  role: "Neocortex",         sub: "Long-Term Memory",    color: "#3b82f6", unitPos: [-1.26, 0.94, 0.94],  targetRegion: "neocortex",     desc: "Searches always-on Permanent Memory (~/.locira/permanent/) for proven rules, skills, and cross-project references." },
    { key: "visual",     role: "Occipital Lobe",    sub: "Visual Cortex",       color: "#2dd4bf", unitPos: [-0.98, 0.22, -1.72], targetRegion: "occipital",     desc: "Searches 512-dimension visual embeddings, Optical Character Recognition text, screenshots, diagrams, and video keyframes in the Occipital Lobe." },
    { key: "archivist",  role: "Temporal Lobe",     sub: "Language and Lexicon",  color: "#fb923c", unitPos: [-1.84, 0.10, 0.06],  targetRegion: "temporal",      desc: "Runs fast full-text keyword and exact-phrase relevance search across titles, content, notes, image text, and transcripts." },
    { key: "associator", role: "Hippocampus",       sub: "Semantic Recall",     color: "#a855f7", unitPos: [1.84, 0.14, 0.14],   targetRegion: "hippocampus",   desc: "Finds conceptually related memories by vector similarity using 384-dimension embeddings, even without exact keywords." },
    { key: "connector",  role: "Corpus Callosum",   sub: "Synapse Graph",       color: "#34d399", unitPos: [1.22, 0.94, -1.00],  targetRegion: "neocortex",     desc: "Walks 1 to 2 hops along linked white-matter tracts (fixes, supports, caused by) to pull connected context." },
    { key: "historian",  role: "Basal Ganglia",     sub: "Timeline and Habits",   color: "#facc15", unitPos: [-1.36, -0.52, 1.06], targetRegion: "basal_ganglia", desc: "Tracks recent activity, upcoming deadline Comets, and probationary lessons close to graduating." },
    { key: "auditor",    role: "Amygdala",          sub: "Trust and Safety",      color: "#f43f5e", unitPos: [1.36, -0.52, 1.06],  targetRegion: "amygdala",      desc: "Checks rules, active warnings, and file integrity while suppressing quarantined low-trust memories." },
  ];

  function computeBrainScale(itemCount) {
    return Math.max(6.8, Math.min(28.0, 6.8 * Math.cbrt(Math.max(50, itemCount || 0) / 50)));
  }

  function hash01(seed) {
    var x = Math.sin(seed * 12.9898 + 78.233) * 43758.5453;
    return x - Math.floor(x);
  }

  function isProvisionalResearchItem(it) {
    return !!(
      it &&
      it.origin === "self_researched" &&
      Number(it.trust_score || 0) < 0.85 &&
      it.lesson_stage !== "graduated"
    );
  }

  /* Compute non-crowded anatomical coordinates distributed cleanly inside each brain lobe. */
  function computeRegionPositions(items, brainScale) {
    var out = new Array(items.length);
    var buckets = {};
    for (var i = 0; i < items.length; i++) {
      var rk = REGIONS[items[i].brain_region] ? items[i].brain_region : "hippocampus";
      if (!buckets[rk]) buckets[rk] = [];
      buckets[rk].push(i);
    }

    var minSep = Math.max(0.95, Math.min(1.75, 1.08 * Math.pow(brainScale / 6.8, 0.45)));
    var minSepSq = minSep * minSep;

    Object.keys(buckets).forEach(function (rk) {
      var idxs = buckets[rk];
      var reg = REGIONS[rk];
      var total = idxs.length;
      for (var k = 0; k < total; k++) {
        var idx = idxs[k];
        var it = items[idx];
        var phi = Math.PI * (3 - Math.sqrt(5));
        var goldenY = 1 - ((k + 0.5) / Math.max(1, total)) * 2;
        var radXZ = Math.sqrt(Math.max(0, 1 - goldenY * goldenY));
        var theta = k * phi + hash01(it.id * 3 + 1) * 1.1;

        var u = Math.cos(theta) * radXZ;
        var w = Math.sin(theta) * radXZ;
        var v = goldenY * 0.88 + (hash01(it.id * 5 + 2) * 2 - 1) * 0.12;
        var rScale = isProvisionalResearchItem(it)
          ? (1.10 + 0.14 * hash01(it.id * 11 + 5))
          : (rk === "neocortex"
            ? (0.70 + 0.22 * hash01(it.id * 11 + 5))
            : (0.28 + 0.66 * Math.cbrt((k + 0.5) / Math.max(1, total) * 0.65 + hash01(it.id * 7 + 3) * 0.35)));

        var side = idx % 2 === 0 ? 1 : -1;
        var x = reg.center[0] + u * reg.radii[0] * rScale;
        if (rk === "temporal" || rk === "hippocampus" || rk === "amygdala") {
          x = side * (Math.abs(x) * 0.42 + reg.radii[0] * 0.48);
        } else if (rk === "neocortex" || rk === "pfc" || rk === "occipital") {
          if (Math.abs(x) < 0.09) x = side * (0.10 + Math.abs(x));
        }
        var y = reg.center[1] + v * reg.radii[1] * rScale;
        var z = reg.center[2] + w * reg.radii[2] * rScale;
        out[idx] = new THREE.Vector3(x * brainScale, y * brainScale, z * brainScale);
      }

      // Pairwise repulsion passes for generous separation across soma + dendrites
      if (total > 1 && total <= 350) {
        for (var pass = 0; pass < 4; pass++) {
          for (var a = 0; a < total; a++) {
            var pa = out[idxs[a]];
            for (var b = a + 1; b < total; b++) {
              var pb = out[idxs[b]];
              var dx = pa.x - pb.x;
              var dy = pa.y - pb.y;
              var dz = pa.z - pb.z;
              var dSq = dx * dx + dy * dy + dz * dz;
              if (dSq > 0.0001 && dSq < minSepSq) {
                var d = Math.sqrt(dSq);
                var push = (minSep - d) * 0.36 / d;
                pa.x += dx * push; pa.y += dy * push; pa.z += dz * push;
                pb.x -= dx * push; pb.y -= dy * push; pb.z -= dz * push;
              }
            }
          }
        }
      }
    });

    return out;
  }

  /* Compute structured 7-constellation Semantic 3D coordinates grouped by brain region & topic. */
  function computeSemanticPositions(items, brainScale) {
    var out = new Array(items.length);
    var buckets = {};
    var regOrder = ["pfc", "neocortex", "hippocampus", "basal_ganglia", "occipital", "temporal", "amygdala"];
    for (var i = 0; i < items.length; i++) {
      var rk = REGIONS[items[i].brain_region] ? items[i].brain_region : "hippocampus";
      if (!buckets[rk]) buckets[rk] = [];
      buckets[rk].push(i);
    }

    var ringR = Math.max(13.0, brainScale * 1.55);
    var minSep = Math.max(0.95, Math.min(1.75, 1.08 * Math.pow(brainScale / 6.8, 0.45)));
    var minSepSq = minSep * minSep;

    regOrder.forEach(function (rk, rIdx) {
      var idxs = buckets[rk] || [];
      var total = idxs.length;
      if (!total) return;

      // Arrange 7 region islands in an elevated ring (with neocortex slightly raised near upper-center)
      var cPos;
      if (rk === "neocortex") {
        cPos = new THREE.Vector3(0, ringR * 0.34, -ringR * 0.18);
      } else {
        var ringIdx = rIdx > 1 ? rIdx - 1 : rIdx;
        var ang = (ringIdx / 6) * Math.PI * 2 + 0.35;
        var elev = ((ringIdx % 2 === 0) ? -0.22 : 0.14) * ringR;
        cPos = new THREE.Vector3(Math.cos(ang) * ringR, elev, Math.sin(ang) * ringR);
      }

      // Sort within region by topic_path -> kind so related subtopics cluster together cleanly
      idxs.sort(function (ia, ib) {
        var ta = String(items[ia].topic_path || items[ia].kind || "");
        var tb = String(items[ib].topic_path || items[ib].kind || "");
        return ta < tb ? -1 : (ta > tb ? 1 : (items[ia].id - items[ib].id));
      });

      var clusterR = Math.max(2.2, Math.cbrt(Math.max(4, total)) * (brainScale * 0.28));
      var phi = Math.PI * (3 - Math.sqrt(5));
      for (var k = 0; k < total; k++) {
        var idx = idxs[k];
        var it = items[idx];
        var gy = 1 - ((k + 0.5) / Math.max(1, total)) * 2;
        var radXZ = Math.sqrt(Math.max(0, 1 - gy * gy));
        var theta = k * phi + hash01(it.id * 7 + 3) * 0.35;
        var shell = isProvisionalResearchItem(it)
          ? (1.26 + 0.16 * hash01(it.id * 13 + 7))
          : (0.42 + 0.58 * Math.cbrt((k + 0.5) / Math.max(1, total)));
        out[idx] = new THREE.Vector3(
          cPos.x + Math.cos(theta) * radXZ * clusterR * shell,
          cPos.y + gy * clusterR * 0.78 * shell,
          cPos.z + Math.sin(theta) * radXZ * clusterR * shell
        );
      }

      if (total > 1 && total <= 350) {
        for (var pass = 0; pass < 3; pass++) {
          for (var a = 0; a < total; a++) {
            var pa = out[idxs[a]];
            for (var b = a + 1; b < total; b++) {
              var pb = out[idxs[b]];
              var dx = pa.x - pb.x;
              var dy = pa.y - pb.y;
              var dz = pa.z - pb.z;
              var dSq = dx * dx + dy * dy + dz * dz;
              if (dSq > 0.0001 && dSq < minSepSq) {
                var d = Math.sqrt(dSq);
                var push = (minSep - d) * 0.36 / d;
                pa.x += dx * push; pa.y += dy * push; pa.z += dz * push;
                pb.x -= dx * push; pb.y -= dy * push; pb.z -= dz * push;
              }
            }
          }
        }
      }
    });

    return out;
  }

  /* 2-stage domain-warped organic gyri/sulci field (0 = deep sulcus crease, 1 = plump gyrus ridge) */
  function gyriField(x, y, z) {
    var wx = x + 0.16 * Math.sin(y * 5.2 + z * 4.1) + 0.10 * Math.cos(z * 7.3 - x * 3.8);
    var wy = y + 0.16 * Math.sin(z * 5.6 - x * 4.4) + 0.10 * Math.cos(x * 6.9 + y * 3.5);
    var wz = z + 0.16 * Math.sin(x * 5.0 + y * 4.7) + 0.10 * Math.cos(y * 7.1 - z * 3.9);
    var f1 = Math.sin(wx * 8.4 + Math.cos(wz * 6.2) * 1.7) * Math.cos(wy * 7.8 + Math.sin(wx * 5.8) * 1.5);
    var f2 = Math.sin(wz * 11.2 - wy * 7.4 + Math.sin(wx * 9.0)) * 0.55;
    var f3 = Math.cos((wx + wy - wz) * 13.5 + Math.sin(wz * 8.6) * 1.4) * 0.30;
    var ridge = 1.0 - Math.abs(f1 * 0.55 + f2 * 0.30 + f3 * 0.15);
    return Math.max(0.0, Math.min(1.0, Math.pow(ridge, 1.35)));
  }

  function createCortexMaterial(baseColorHex, rimColorHex, specColorHex, opacityBase) {
    return new THREE.ShaderMaterial({
      uniforms: {
        uBaseColor: { value: new THREE.Color(baseColorHex) },
        uRimColor: { value: new THREE.Color(rimColorHex) },
        uSpecColor: { value: new THREE.Color(specColorHex || "#e0f2fe") },
        uOpacity: { value: opacityBase },
        uDimFactor: { value: 1.0 },
      },
      vertexShader: [
        "attribute float aSulcus;",
        "varying vec3 vNormalView;",
        "varying vec3 vViewDir;",
        "varying float vSulcus;",
        "void main() {",
        "  vSulcus = aSulcus;",
        "  vec4 mvPos = modelViewMatrix * vec4(position, 1.0);",
        "  vNormalView = normalize(normalMatrix * normal);",
        "  vViewDir = normalize(-mvPos.xyz);",
        "  gl_Position = projectionMatrix * mvPos;",
        "}",
      ].join("\n"),
      fragmentShader: [
        "uniform vec3 uBaseColor;",
        "uniform vec3 uRimColor;",
        "uniform vec3 uSpecColor;",
        "uniform float uOpacity;",
        "uniform float uDimFactor;",
        "varying vec3 vNormalView;",
        "varying vec3 vViewDir;",
        "varying float vSulcus;",
        "void main() {",
        "  vec3 N = normalize(vNormalView);",
        "  vec3 V = normalize(vViewDir);",
        "  vec3 L = normalize(vec3(0.45, 0.72, 0.55));",
        "  vec3 H = normalize(L + V);",
        "  float ndotv = clamp(abs(dot(N, V)), 0.0, 1.0);",
        "  float ndotl = clamp(dot(N, L) * 0.5 + 0.5, 0.0, 1.0);",
        "  float fresnel = pow(1.0 - ndotv, 2.2);",
        "  float spec = pow(max(dot(N, H), 0.0), 22.0) * (0.28 + 0.72 * vSulcus);",
        "  vec3 sulcusCrease = uBaseColor * 0.16;",
        "  vec3 gyrusSurf = mix(sulcusCrease, uBaseColor * (0.68 + 0.55 * ndotl), smoothstep(0.12, 0.92, vSulcus));",
        "  vec3 col = mix(gyrusSurf, uRimColor * 1.18, clamp(fresnel * 1.25, 0.0, 1.0)) + uSpecColor * spec * 0.65;",
        "  col *= mix(0.38, 1.0, uDimFactor);",
        "  float alpha = clamp((uOpacity * (0.48 + 0.58 * vSulcus) + fresnel * 0.44 + spec * 0.24) * uDimFactor, 0.04, 0.66);",
        "  gl_FragColor = vec4(col, alpha);",
        "}",
      ].join("\n"),
      transparent: true,
      depthWrite: false,
      side: THREE.FrontSide,
    });
  }

  /* Sculpt 1 continuous whole-brain cerebrum mesh across left + center + right (no center gap). */
  function sculptUnifiedCerebrumGeometry() {
    var geo = new THREE.SphereGeometry(1.0, 112, 84);
    var pos = geo.attributes.position;
    var sulcusAttr = new Float32Array(pos.count);

    for (var i = 0; i < pos.count; i++) {
      var ux = pos.getX(i);
      var uy = pos.getY(i);
      var uz = pos.getZ(i);

      // Continuous brain width (0.86 half-width = full symmetrical cerebrum connected across x=0)
      var x = ux * 0.86;
      var y = uy * 0.78;
      var z = uz * 1.18;

      var frontFactor = Math.max(0.0, uz);
      var backFactor = Math.max(0.0, -uz);
      x *= 1.0 - 0.18 * frontFactor * frontFactor - 0.22 * backFactor * backFactor;
      y *= 1.0 - 0.13 * frontFactor * frontFactor - 0.16 * backFactor * backFactor;
      y += 0.12 * Math.exp(-uz * uz * 2.1) * (1.0 - Math.max(0.0, -uy));

      // Gently flatten underside of frontal & occipital base
      if (y < -0.24) y = -0.24 + (y + 0.24) * 0.42;

      // Symmetrical Temporal Lobes bulging laterally & inferiorly on both sides
      var tempMask = Math.exp(-Math.pow((uz - 0.14) / 0.45, 2.0)) * Math.exp(-Math.pow((uy + 0.36) / 0.34, 2.0));
      var absUx = Math.abs(ux);
      var sideSign = ux >= 0 ? 1.0 : -1.0;
      if (absUx > 0.25) {
        x += sideSign * tempMask * absUx * 0.16;
        y -= tempMask * 0.21 * absUx;
        z += tempMask * 0.06 * absUx;
      }

      // Symmetrical Sylvian (Lateral) Fissures above both temporal lobes
      var sylvianLine = -0.14 + 0.30 * (uz - 0.15);
      var distSyl = Math.abs(uy - sylvianLine);
      var sylCrease = 0.0;
      if (uz > -0.35 && uz < 0.65 && absUx > 0.38) {
        sylCrease = Math.exp(-Math.pow(distSyl / 0.085, 2.0)) * (absUx - 0.30);
        x -= sideSign * sylCrease * 0.085;
      }

      // Realistic shallow midline longitudinal fissure groove (solid center, never split apart!)
      var midGrooveTop = Math.exp(-Math.pow(ux / 0.11, 2.0)) * Math.max(0.0, uy + 0.35);
      var midCrease = Math.min(1.0, midGrooveTop * 1.15);
      y -= midCrease * 0.075;

      // Mirror-perturbed organic cortical gyri/sulci folds across left, center, and right
      var ridge = gyriField(x * 1.16, y * 1.16, z * 1.16);
      var foldVal = ridge * (1.0 - 0.72 * midCrease) * (1.0 - 0.55 * Math.min(1.0, sylCrease));
      var disp = (foldVal - 0.40) * 0.078;
      var len = Math.sqrt(ux * ux + uy * uy + uz * uz) || 1.0;
      x += (ux / len) * disp;
      y += (uy / len) * disp;
      z += (uz / len) * disp;

      pos.setXYZ(i, x, y, z);
      sulcusAttr[i] = foldVal;
    }

    geo.setAttribute("aSulcus", new THREE.BufferAttribute(sulcusAttr, 1));
    geo.computeVertexNormals();
    return geo;
  }

  /* Sculpt 1 continuous golden-amber Cerebellum (left lobe + central vermis + right lobe). */
  function sculptUnifiedCerebellumGeometry() {
    var geo = new THREE.SphereGeometry(1.0, 64, 44);
    var pos = geo.attributes.position;
    var sulcusAttr = new Float32Array(pos.count);

    for (var i = 0; i < pos.count; i++) {
      var ux = pos.getX(i);
      var uy = pos.getY(i);
      var uz = pos.getZ(i);

      // Bilateral cerebellum lobes joined cleanly across central vermis
      var vermisNotch = Math.exp(-Math.pow(ux / 0.18, 2.0));
      var x = ux * 0.64;
      var y = uy * (0.27 - vermisNotch * 0.04) - 0.56;
      var z = uz * (0.33 - vermisNotch * 0.05) - 0.71;

      var folia = 0.5 + 0.5 * Math.sin(uy * 34.0 + Math.abs(ux) * 2.8 + uz * 1.4);
      var disp = (folia - 0.5) * 0.028;
      x += ux * disp;
      y += uy * disp;
      z += uz * disp;

      pos.setXYZ(i, x, y, z);
      sulcusAttr[i] = folia * (1.0 - vermisNotch * 0.25);
    }
    geo.setAttribute("aSulcus", new THREE.BufferAttribute(sulcusAttr, 1));
    geo.computeVertexNormals();
    return geo;
  }

  function buildBrainstemGeometry() {
    var curve = new THREE.CatmullRomCurve3([
      new THREE.Vector3(0, -0.18, -0.16),
      new THREE.Vector3(0, -0.44, -0.20),
      new THREE.Vector3(0, -0.76, -0.32),
      new THREE.Vector3(0, -1.18, -0.43),
    ]);
    var geo = new THREE.TubeGeometry(curve, 28, 0.16, 22, false);
    var pos = geo.attributes.position;
    var sulcusAttr = new Float32Array(pos.count);
    for (var i = 0; i < pos.count; i++) {
      var x = pos.getX(i);
      var y = pos.getY(i);
      var z = pos.getZ(i);
      var pons = Math.exp(-Math.pow((y + 0.48) / 0.16, 2.0));
      var taper = y < -0.5 ? Math.max(0.55, 1.0 + (y + 0.5) * 0.62) : 1.0;
      x *= taper * (1.0 + pons * 0.34);
      if (z > -0.22) z += pons * 0.085;
      pos.setXYZ(i, x, y, z);
      sulcusAttr[i] = 0.72;
    }
    geo.setAttribute("aSulcus", new THREE.BufferAttribute(sulcusAttr, 1));
    geo.computeVertexNormals();
    return geo;
  }

  function buildAnatomicalBrain(scene) {
    var group = new THREE.Group();
    var cortexMat = createCortexMaterial("#1e3a5f", "#64748b", "#e2e8f0", 0.15);
    var cerebMat = createCortexMaterial("#b45309", "#fbbf24", "#fef3c7", 0.24);
    var stemMat = createCortexMaterial("#92400e", "#f59e0b", "#fde68a", 0.28);

    group.add(new THREE.Mesh(sculptUnifiedCerebrumGeometry(), cortexMat));
    group.add(new THREE.Mesh(sculptUnifiedCerebellumGeometry(), cerebMat));
    group.add(new THREE.Mesh(buildBrainstemGeometry(), stemMat));

    var ccCurve = new THREE.CatmullRomCurve3([
      new THREE.Vector3(0, 0.06, 0.36),
      new THREE.Vector3(0, 0.20, 0.04),
      new THREE.Vector3(0, 0.08, -0.34),
    ]);
    var ccGeo = new THREE.TubeGeometry(ccCurve, 20, 0.09, 10, false);
    ccGeo.scale(1.8, 0.55, 1.0);
    var ccMat = new THREE.MeshBasicMaterial({ color: 0x93c5fd, transparent: true, opacity: 0.10, depthWrite: false });
    group.add(new THREE.Mesh(ccGeo, ccMat));

    [-1, 1].forEach(function (side) {
      var hipCurve = new THREE.CatmullRomCurve3([
        new THREE.Vector3(side * 0.20, -0.18, 0.20),
        new THREE.Vector3(side * 0.24, -0.14, -0.04),
        new THREE.Vector3(side * 0.18, -0.02, -0.24),
      ]);
      group.add(new THREE.Mesh(
        new THREE.TubeGeometry(hipCurve, 16, 0.042, 8, false),
        new THREE.MeshBasicMaterial({ color: 0xa855f7, transparent: true, opacity: 0.16, depthWrite: false })
      ));
      var amyg = new THREE.Mesh(
        new THREE.SphereGeometry(0.06, 12, 10),
        new THREE.MeshBasicMaterial({ color: 0xf43f5e, transparent: true, opacity: 0.20, depthWrite: false })
      );
      amyg.position.set(side * 0.20, -0.22, 0.28);
      group.add(amyg);
    });

    scene.add(group);
    return {
      group: group,
      materials: [cortexMat, cerebMat, stemMat],
      setDimFactor: function (v) {
        cortexMat.uniforms.uDimFactor.value = v;
        cerebMat.uniforms.uDimFactor.value = v;
        stemMat.uniforms.uDimFactor.value = v;
        ccMat.opacity = 0.10 * v;
      },
    };
  }

  /* Append a tapered curved 5-sided dendrite branch into raw vertex/normal/aPart arrays. */
  function appendTaperedBranch(curve, segs, rStart, rEnd, pStart, pEnd, outPos, outNorm, outPart) {
    var radSegs = 5;
    var frames = curve.computeFrenetFrames(segs, false);
    var rings = [];
    for (var s = 0; s <= segs; s++) {
      var t = s / segs;
      var pt = curve.getPointAt(t);
      var N = frames.normals[s];
      var B = frames.binormals[s];
      // Taper smoothly with gentle flare at soma root
      var flare = t < 0.2 ? (1.0 + (0.2 - t) * 1.8) : 1.0;
      var r = (rStart + (rEnd - rStart) * t) * flare;
      var ring = [];
      for (var j = 0; j < radSegs; j++) {
        var ang = (j / radSegs) * Math.PI * 2;
        var ca = Math.cos(ang), sa = Math.sin(ang);
        var nx = N.x * ca + B.x * sa;
        var ny = N.y * ca + B.y * sa;
        var nz = N.z * ca + B.z * sa;
        ring.push({
          px: pt.x + nx * r, py: pt.y + ny * r, pz: pt.z + nz * r,
          nx: nx, ny: ny, nz: nz, part: pStart + (pEnd - pStart) * t,
        });
      }
      rings.push(ring);
    }
    for (var s2 = 0; s2 < segs; s2++) {
      var r0 = rings[s2], r1 = rings[s2 + 1];
      for (var j2 = 0; j2 < radSegs; j2++) {
        var jn = (j2 + 1) % radSegs;
        var a = r0[j2], b = r0[jn], c = r1[j2], d = r1[jn];
        outPos.push(a.px, a.py, a.pz, b.px, b.py, b.pz, c.px, c.py, c.pz);
        outNorm.push(a.nx, a.ny, a.nz, b.nx, b.ny, b.nz, c.nx, c.ny, c.nz);
        outPart.push(a.part, b.part, c.part);
        outPos.push(b.px, b.py, b.pz, d.px, d.py, d.pz, c.px, c.py, c.pz);
        outNorm.push(b.nx, b.ny, b.nz, d.nx, d.ny, d.nz, c.nx, c.ny, c.nz);
        outPart.push(b.part, d.part, c.part);
      }
    }
  }

  /* Create 1 sculpted biological neuron BufferGeometry (soma + 7 branching curved dendrites anchored at soma center). */
  function createBiologicalNeuronGeometry() {
    var dirs = [
      new THREE.Vector3( 1.0,  0.35,  0.20).normalize(),
      new THREE.Vector3(-0.9,  0.42, -0.32).normalize(),
      new THREE.Vector3( 0.25, 0.96, -0.22).normalize(),
      new THREE.Vector3(-0.30, -0.92, 0.30).normalize(),
      new THREE.Vector3( 0.35, -0.22, 0.92).normalize(),
      new THREE.Vector3(-0.42,  0.18,-0.88).normalize(),
      new THREE.Vector3( 0.72, -0.58,-0.40).normalize(),
    ];

    var somaGeo = new THREE.SphereGeometry(0.24, 14, 10).toNonIndexed();
    var sPos = somaGeo.attributes.position;
    var sNorm = somaGeo.attributes.normal;
    var outPos = [];
    var outNorm = [];
    var outPart = [];

    for (var i = 0; i < sPos.count; i++) {
      var x = sPos.getX(i), y = sPos.getY(i), z = sPos.getZ(i);
      var vx = new THREE.Vector3(x, y, z).normalize();
      var pull = 0.0;
      for (var d = 0; d < dirs.length; d++) {
        var dot = Math.max(0.0, vx.dot(dirs[d]));
        pull += Math.pow(dot, 5.0) * 0.11;
      }
      var scale = 1.0 + pull;
      outPos.push(x * scale, y * scale, z * scale);
      outNorm.push(sNorm.getX(i), sNorm.getY(i), sNorm.getZ(i));
      outPart.push(0.0);
    }

    dirs.forEach(function (dir, idx) {
      var len = 0.66 + (idx % 3) * 0.14;
      var ortho = new THREE.Vector3(dir.y, -dir.z, dir.x).normalize();
      // Start at exact soma center (0,0,0) so every dendrite root anchors seamlessly inside the soma
      var p0 = new THREE.Vector3(0, 0, 0);
      var pRoot = dir.clone().multiplyScalar(0.20);
      var p1 = dir.clone().multiplyScalar(len * 0.50).addScaledVector(ortho, 0.13 * (idx % 2 === 0 ? 1 : -1));
      var p2 = dir.clone().multiplyScalar(len).addScaledVector(ortho, -0.09 * (idx % 2 === 0 ? 1 : -1));
      var curve = new THREE.CatmullRomCurve3([p0, pRoot, p1, p2]);
      appendTaperedBranch(curve, 7, 0.088, 0.008, 0.04, 1.0, outPos, outNorm, outPart);

      // Forked secondary twig on 3 primary dendrites
      if (idx < 3) {
        var forkOrigin = p1.clone();
        var sideDir = ortho.clone().multiplyScalar(idx % 2 === 0 ? 1 : -1).addScaledVector(dir, 0.55).normalize();
        var forkEnd = forkOrigin.clone().addScaledVector(sideDir, 0.34);
        var forkMid = forkOrigin.clone().lerp(forkEnd, 0.5).add(new THREE.Vector3(0, 0.07, 0));
        var fCurve = new THREE.CatmullRomCurve3([forkOrigin, forkMid, forkEnd]);
        appendTaperedBranch(fCurve, 4, 0.032, 0.006, 0.50, 1.0, outPos, outNorm, outPart);
      }
    });

    var geo = new THREE.BufferGeometry();
    geo.setAttribute("position", new THREE.Float32BufferAttribute(outPos, 3));
    geo.setAttribute("normal", new THREE.Float32BufferAttribute(outNorm, 3));
    geo.setAttribute("aPart", new THREE.Float32BufferAttribute(outPart, 1));
    return geo;
  }

  /* Build 1 merged 3D BufferGeometry of translucent curved axon tubes connecting ALL neurons to each other & brain centers. */
  function buildMergedAxonTubes(edges, nodes, nodeById, brainScale, useSemantic, collisionsOnly, enabledEdgeTypes) {
    var scaleRatio = Math.max(0.85, (brainScale || 6.2) / 6.2);
    var coreAnchor = new THREE.Vector3(0, 0.08 * (brainScale || 6.2), 0);
    function posOf(nd) { return useSemantic ? nd.semPos : nd.brainPos; }

    var positions = [];
    var normals = [];
    var progresses = [];
    var pulseStarts = [];
    var pulseDurs = [];
    var fadeStarts = [];
    var pulseDirs = [];
    var baseColors = [];
    var pulseColors = [];
    var lits = [];
    var tractEntries = [];
    var adjByNodeId = {};
    var pairSeen = {};

    function addPair(srcId, dstId, baseCol, isReal, relName) {
      if (srcId === dstId) return;
      var k = Math.min(srcId, dstId) + ":" + Math.max(srcId, dstId);
      if (pairSeen[k]) return;
      var a = nodeById[srcId];
      var b = nodeById[dstId];
      if (!a || !b) return;
      var aPos = posOf(a);
      var bPos = posOf(b);
      var dist = aPos.distanceTo(bPos);
      if (dist < 0.05) return;
      pairSeen[k] = true;

      var mid = aPos.clone().add(bPos).multiplyScalar(0.5);
      if (!useSemantic && (aPos.x * bPos.x < 0 || dist > (brainScale || 6.2) * 0.65)) {
        // Curve commissural and long inter-lobe white-matter tracts gently inward through the core
        var toCore = coreAnchor.clone().sub(mid);
        if (toCore.lengthSq() > 0.0001) {
          toCore.normalize();
          mid.addScaledVector(toCore, Math.min(dist * 0.16, (brainScale || 6.2) * 0.22));
        }
      } else {
        var abDir = bPos.clone().sub(aPos).normalize();
        var radial = mid.lengthSq() > 0.01 ? mid.clone().normalize() : new THREE.Vector3(0, 1, 0);
        var perp = radial.clone().addScaledVector(abDir, -radial.dot(abDir));
        if (perp.lengthSq() < 0.0001) perp.set(0, 1, 0);
        perp.normalize();
        mid.addScaledVector(perp, Math.min(dist * 0.09, (brainScale || 6.2) * 0.14));
      }
      var curve = new THREE.QuadraticBezierCurve3(aPos, mid, bPos);

      var segs = 10;
      var radSegs = 6;
      var startVert = positions.length / 3;

      // Rotation-minimizing parallel-transport frame avoids Frenet 180-deg twists on gently curved axons
      var T0 = curve.getTangentAt(0).normalize();
      var refAxis = Math.abs(T0.y) < 0.9 ? new THREE.Vector3(0, 1, 0) : new THREE.Vector3(1, 0, 0);
      var N = new THREE.Vector3().crossVectors(refAxis, T0);
      if (N.lengthSq() < 0.0001) N.set(0, 0, 1);
      N.normalize();
      var B = new THREE.Vector3().crossVectors(T0, N).normalize();

      var rings = [];
      for (var s = 0; s <= segs; s++) {
        var t = s / segs;
        var pt = curve.getPointAt(t);
        if (s > 0) {
          var T = curve.getTangentAt(t).normalize();
          N = N.clone().addScaledVector(T, -N.dot(T));
          if (N.lengthSq() < 0.0001) {
            var fb = Math.abs(T.y) < 0.9 ? new THREE.Vector3(0, 1, 0) : new THREE.Vector3(1, 0, 0);
            N.crossVectors(fb, T);
          }
          N.normalize();
          B = new THREE.Vector3().crossVectors(T, N).normalize();
        }
        // Flared hillock collar at both soma centers, delicate proportional lumen in mid-axon
        var waist = 1.0 - 0.50 * Math.sin(t * Math.PI);
        var r = (isReal ? 0.032 : 0.022) * scaleRatio * waist;
        var ring = [];
        for (var j = 0; j < radSegs; j++) {
          var ang = (j / radSegs) * Math.PI * 2;
          var ca = Math.cos(ang), sa = Math.sin(ang);
          var nx = N.x * ca + B.x * sa;
          var ny = N.y * ca + B.y * sa;
          var nz = N.z * ca + B.z * sa;
          ring.push({ px: pt.x + nx * r, py: pt.y + ny * r, pz: pt.z + nz * r, nx: nx, ny: ny, nz: nz, prog: t });
        }
        rings.push(ring);
      }

      var cR = baseCol.r, cG = baseCol.g, cB = baseCol.b;
      function pushVert(v) {
        positions.push(v.px, v.py, v.pz);
        normals.push(v.nx, v.ny, v.nz);
        progresses.push(v.prog);
        pulseStarts.push(-1.0);
        pulseDurs.push(0.70);
        fadeStarts.push(-1.0);
        pulseDirs.push(1.0);
        baseColors.push(cR, cG, cB);
        pulseColors.push(0.22, 0.74, 0.97);
        lits.push(0.0);
      }

      for (var s2 = 0; s2 < segs; s2++) {
        var r0 = rings[s2], r1 = rings[s2 + 1];
        for (var j2 = 0; j2 < radSegs; j2++) {
          var jn = (j2 + 1) % radSegs;
          var va = r0[j2], vb = r0[jn], vc = r1[j2], vd = r1[jn];
          pushVert(va); pushVert(vb); pushVert(vc);
          pushVert(vb); pushVert(vd); pushVert(vc);
        }
      }

      var vertCount = positions.length / 3 - startVert;
      var tractIdx = tractEntries.length;
      tractEntries.push({ src: srcId, dst: dstId, rel: relName || "", startVert: startVert, vertCount: vertCount });
      if (!adjByNodeId[srcId]) adjByNodeId[srcId] = [];
      if (!adjByNodeId[dstId]) adjByNodeId[dstId] = [];
      adjByNodeId[srcId].push({ tractIdx: tractIdx, neighborId: dstId, forward: true, rel: relName || "" });
      adjByNodeId[dstId].push({ tractIdx: tractIdx, neighborId: srcId, forward: false, rel: relName || "" });
    }

    // 1. Add prioritized database edges with per-node degree cap so hubs never fan into a dense mesh
    var EDGE_COLOR_OBJ = {};
    Object.keys(EDGE_TYPES).forEach(function (k) {
      EDGE_COLOR_OBJ[k] = new THREE.Color(EDGE_TYPES[k].color);
    });
    var maxTubes = Math.min(1200, Math.max(220, Math.floor(nodes.length * 3.0)));
    var maxDbDeg = useSemantic ? 3 : 4;
    var dbDeg = {};
    var relPrio = {
      contradicts: 5, collides_at_limit: 5, incompatible_parameterization: 5, caveat_for: 5,
      fixes: 4, supersedes: 4, consolidated_from: 4, caused_by: 4, part_of: 3, supports: 3, references_project: 3, relates_to: 2, depicts: 2, similar_to: 1
    };
    var sortedEdges = (edges || []).slice().sort(function (ea, eb) {
      var pa = relPrio[ea.rel] || 1;
      var pb = relPrio[eb.rel] || 1;
      if (pa !== pb) return pb - pa;
      return (eb.strength || eb.weight || 0.5) - (ea.strength || ea.weight || 0.5);
    });
    for (var ei = 0; ei < sortedEdges.length && tractEntries.length < maxTubes; ei++) {
      var e = sortedEdges[ei];
      var cat = classifyEdgeRel(e.rel);
      var isColl = EDGE_TYPES[cat] && EDGE_TYPES[cat].group === "collision";
      if (collisionsOnly && !isColl) continue;
      if (enabledEdgeTypes && enabledEdgeTypes[cat] === false) continue;
      var a = nodeById[e.src];
      var b = nodeById[e.dst];
      if (!a || !b || !a.visible || !b.visible) continue;
      if (!isColl && ((dbDeg[e.src] || 0) >= maxDbDeg || (dbDeg[e.dst] || 0) >= maxDbDeg)) continue;
      var prevCount = tractEntries.length;
      addPair(e.src, e.dst, EDGE_COLOR_OBJ[cat] || EDGE_COLOR_OBJ.associative, true, e.rel);
      if (tractEntries.length > prevCount) {
        dbDeg[e.src] = (dbDeg[e.src] || 0) + 1;
        dbDeg[e.dst] = (dbDeg[e.dst] || 0) + 1;
      }
    }

    // 2. Identify anatomical lobe centers, central brain hub, and left/right hemisphere commissures
    var hubByRegion = {};
    var leftByRegion = {};
    var rightByRegion = {};
    var brainCenterTarget = new THREE.Vector3(0, -0.10 * brainScale, 0);
    var brainCenterHub = null;
    var bestCenterDist = Infinity;

    Object.keys(REGIONS).forEach(function (rk) {
      var rc = REGIONS[rk].center;
      var rTarget = new THREE.Vector3(rc[0] * brainScale, rc[1] * brainScale, rc[2] * brainScale);
      var bestNode = null, bestD = Infinity;
      var bestL = null, bestLD = Infinity;
      var bestR = null, bestRD = Infinity;

      for (var nIdx = 0; nIdx < nodes.length; nIdx++) {
        var nd = nodes[nIdx];
        if (nd.item.brain_region !== rk) continue;
        var np = posOf(nd);
        var dReg = np.distanceToSquared(rTarget);
        if (dReg < bestD) { bestD = dReg; bestNode = nd; }
        if (np.x < 0 && dReg < bestLD) { bestLD = dReg; bestL = nd; }
        if (np.x >= 0 && dReg < bestRD) { bestRD = dReg; bestR = nd; }
      }
      if (bestNode) hubByRegion[rk] = bestNode;
      if (bestL) leftByRegion[rk] = bestL;
      if (bestR) rightByRegion[rk] = bestR;
    });

    for (var ci = 0; ci < nodes.length; ci++) {
      var cn = nodes[ci];
      var dCenter = posOf(cn).distanceToSquared(brainCenterTarget);
      var effCenterD = cn.item.brain_region === "hippocampus" ? dCenter * 0.55 : dCenter;
      if (effCenterD < bestCenterDist) {
        bestCenterDist = effCenterD;
        brainCenterHub = cn;
      }
    }

    var geo = null;
    if (positions.length > 0) {
      geo = new THREE.BufferGeometry();
      geo.setAttribute("position", new THREE.Float32BufferAttribute(positions, 3));
      geo.setAttribute("normal", new THREE.Float32BufferAttribute(normals, 3));
      geo.setAttribute("aProgress", new THREE.Float32BufferAttribute(progresses, 1));
      geo.setAttribute("aPulseStart", new THREE.Float32BufferAttribute(pulseStarts, 1));
      geo.setAttribute("aPulseDur", new THREE.Float32BufferAttribute(pulseDurs, 1));
      geo.setAttribute("aFadeStart", new THREE.Float32BufferAttribute(fadeStarts, 1));
      geo.setAttribute("aPulseDir", new THREE.Float32BufferAttribute(pulseDirs, 1));
      geo.setAttribute("aBaseColor", new THREE.Float32BufferAttribute(baseColors, 3));
      geo.setAttribute("aPulseColor", new THREE.Float32BufferAttribute(pulseColors, 3));
      geo.setAttribute("aLit", new THREE.Float32BufferAttribute(lits, 1));
    }

    return { geometry: geo, entries: tractEntries, adj: adjByNodeId, hubByRegion: hubByRegion, brainCenterHub: brainCenterHub };
  }

  /* Create 1 transient curved translucent 3D launch/return beam tube with streak attributes. */
  function createStreakTubeMesh(startPos, endPos, colorHex, startTime, duration, brainScale, radiusMul, fadeStartTime, baseOpacity) {
    var scaleRatio = Math.max(0.85, (brainScale || 6.2) / 6.2);
    var rMul = radiusMul || 1.0;
    var mid = startPos.clone().lerp(endPos, 0.5);
    mid.y += Math.max(0.35 * scaleRatio, startPos.distanceTo(endPos) * 0.11);
    var curve = new THREE.QuadraticBezierCurve3(startPos, mid, endPos);
    var geo = new THREE.TubeGeometry(curve, 22, 0.048 * scaleRatio * rMul, 8, false);
    var count = geo.attributes.position.count;
    var uv = geo.attributes.uv;

    var prog = new Float32Array(count);
    var pStart = new Float32Array(count);
    var pDur = new Float32Array(count);
    var fStart = new Float32Array(count);
    var pDir = new Float32Array(count);
    var bCol = new Float32Array(count * 3);
    var pCol = new Float32Array(count * 3);
    var lit = new Float32Array(count);
    var col = new THREE.Color(colorHex || "#38bdf8");
    var fVal = fadeStartTime != null ? fadeStartTime : (startTime + duration);

    for (var i = 0; i < count; i++) {
      prog[i] = uv ? uv.getX(i) : 0.5;
      pStart[i] = startTime;
      pDur[i] = duration;
      fStart[i] = fVal;
      pDir[i] = 1.0;
      bCol[i * 3] = col.r; bCol[i * 3 + 1] = col.g; bCol[i * 3 + 2] = col.b;
      pCol[i * 3] = col.r; pCol[i * 3 + 1] = col.g; pCol[i * 3 + 2] = col.b;
      lit[i] = 0.0;
    }

    geo.setAttribute("aProgress", new THREE.BufferAttribute(prog, 1));
    geo.setAttribute("aPulseStart", new THREE.BufferAttribute(pStart, 1));
    geo.setAttribute("aPulseDur", new THREE.BufferAttribute(pDur, 1));
    geo.setAttribute("aFadeStart", new THREE.BufferAttribute(fStart, 1));
    geo.setAttribute("aPulseDir", new THREE.BufferAttribute(pDir, 1));
    geo.setAttribute("aBaseColor", new THREE.BufferAttribute(bCol, 3));
    geo.setAttribute("aPulseColor", new THREE.BufferAttribute(pCol, 3));
    geo.setAttribute("aLit", new THREE.BufferAttribute(lit, 1));

    var mat = FG.synapse.createAxonTubeMaterial();
    mat.uniforms.uBaseOpacity.value = baseOpacity != null ? baseOpacity : 0.0;
    var mesh = new THREE.Mesh(geo, mat);
    return { mesh: mesh, mat: mat };
  }

  function drawRoundedRect(ctx, x, y, w, h, r) {
    ctx.beginPath();
    ctx.moveTo(x + r, y);
    ctx.lineTo(x + w - r, y);
    ctx.quadraticCurveTo(x + w, y, x + w, y + r);
    ctx.lineTo(x + w, y + h - r);
    ctx.quadraticCurveTo(x + w, y + h, x + w - r, y + h);
    ctx.lineTo(x + r, y + h);
    ctx.quadraticCurveTo(x, y + h, x, y + h - r);
    ctx.lineTo(x, y + r);
    ctx.quadraticCurveTo(x, y, x + r, y);
    ctx.closePath();
  }

  function makeRoleSprite(name, sub, colorHex) {
    var c = document.createElement("canvas");
    c.width = 400; c.height = 116;
    var ctx = c.getContext("2d");
    ctx.fillStyle = "rgba(8, 15, 32, 0.88)";
    ctx.strokeStyle = colorHex;
    ctx.lineWidth = 3.5;
    drawRoundedRect(ctx, 6, 8, 388, 100, 22);
    ctx.fill();
    ctx.stroke();

    ctx.fillStyle = colorHex;
    ctx.beginPath();
    ctx.arc(38, 44, 10, 0, Math.PI * 2);
    ctx.fill();

    ctx.fillStyle = "#f8fafc";
    ctx.font = "bold 28px sans-serif";
    ctx.fillText(name, 62, 52, 315);

    ctx.fillStyle = "#cbd5e1";
    ctx.font = "20px sans-serif";
    ctx.fillText(sub, 62, 84, 315);

    var tex = new THREE.CanvasTexture(c);
    tex.needsUpdate = true;
    var mat = new THREE.SpriteMaterial({
      map: tex,
      transparent: true,
      depthTest: false,
      depthWrite: false,
      fog: false,
    });
    var sp = new THREE.Sprite(mat);
    sp.scale.set(3.4, 1.0, 1);
    sp.renderOrder = 999;
    return sp;
  }

  function buildResearchTeam(scene) {
    var teamGroup = new THREE.Group();
    var teamHitMeshes = [];
    var profile = [
      new THREE.Vector2(0.00, -1.00),
      new THREE.Vector2(0.32, -1.00),
      new THREE.Vector2(0.24, -0.45),
      new THREE.Vector2(0.42,  0.10),
      new THREE.Vector2(0.14,  0.24),
      new THREE.Vector2(0.12,  0.34),
      new THREE.Vector2(0.21,  0.50),
      new THREE.Vector2(0.23,  0.66),
      new THREE.Vector2(0.16,  0.82),
      new THREE.Vector2(0.00,  0.86),
    ];
    var bodyGeo = new THREE.LatheGeometry(profile, 20);
    var ringGeo = new THREE.RingGeometry(0.42, 0.56, 28);
    ringGeo.rotateX(-Math.PI / 2);

    var members = {};
    TEAM_SPECS.forEach(function (spec) {
      var g = new THREE.Group();
      var holoMat = FG.synapse.createHologramPersonMaterial(spec.color);
      var body = new THREE.Mesh(bodyGeo, holoMat);
      body.userData.teamMember = spec;
      g.add(body);
      teamHitMeshes.push(body);

      var ringMat = new THREE.MeshBasicMaterial({
        color: new THREE.Color(spec.color),
        transparent: true,
        opacity: 0.35,
        side: THREE.DoubleSide,
        blending: THREE.AdditiveBlending,
        depthWrite: false,
      });
      var ring = new THREE.Mesh(ringGeo, ringMat);
      ring.position.y = -1.0;
      g.add(ring);

      var coreOrb = new THREE.Mesh(
        new THREE.SphereGeometry(0.11, 12, 10),
        new THREE.MeshBasicMaterial({
          color: new THREE.Color(spec.color),
          transparent: true,
          opacity: 0.78,
          blending: THREE.AdditiveBlending,
          depthWrite: false,
        })
      );
      coreOrb.position.set(0, 0, 0);
      g.add(coreOrb);

      var sprite = makeRoleSprite(spec.role, spec.sub, spec.color);
      sprite.position.set(0, 1.42, 0);
      g.add(sprite);

      teamGroup.add(g);
      members[spec.key] = {
        spec: spec,
        group: g,
        holoMat: holoMat,
        ringMat: ringMat,
        sprite: sprite,
        activeUntil: 0,
        worldAnchor: new THREE.Vector3(),
      };
    });

    scene.add(teamGroup);

    function layout(brainScale, showLabels) {
      var figScale = Math.max(1.15, Math.min(2.6, brainScale * 0.175));
      Object.keys(members).forEach(function (k) {
        var m = members[k];
        var up = m.spec.unitPos;
        m.group.position.set(up[0] * brainScale, up[1] * brainScale, up[2] * brainScale);
        m.group.scale.setScalar(figScale);
        m.group.lookAt(0, up[1] * brainScale * 0.25, 0);
        // Anchor directly at the person's chest center orb
        m.worldAnchor.copy(m.group.position);
        m.sprite.visible = showLabels !== false;
      });
    }

    layout(6.2, true);
    return { group: teamGroup, members: members, hitMeshes: teamHitMeshes, layout: layout };
  }

  FG.scene = {
    BrainAtlas: function (canvas, callbacks) {
      var renderer = new THREE.WebGLRenderer({ canvas: canvas, antialias: true, alpha: true, powerPreference: "low-power" });
      renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 1.5));
      renderer.setSize(window.innerWidth, window.innerHeight);
      var started = false;
      var contextLost = false;
      canvas.addEventListener("webglcontextlost", function (e) {
        e.preventDefault();
        contextLost = true;
        renderer.setAnimationLoop(null);
        console.warn("Brain Atlas WebGL context lost; paused rendering.");
      });
      canvas.addEventListener("webglcontextrestored", function () {
        contextLost = false;
        console.info("Brain Atlas WebGL context restored.");
        if (started && !document.hidden) renderer.setAnimationLoop(renderLoop);
      });
      document.addEventListener("visibilitychange", function () {
        if (!started) return;
        if (document.hidden || contextLost) {
          renderer.setAnimationLoop(null);
        } else {
          markActive();
          renderer.setAnimationLoop(renderLoop);
        }
      });
      window.addEventListener("pagehide", function () {
        renderer.setAnimationLoop(null);
      });

      var scene = new THREE.Scene();
      scene.background = new THREE.Color(0x030611);
      scene.fog = new THREE.FogExp2(0x030611, 0.012);

      var camera = new THREE.PerspectiveCamera(48, window.innerWidth / window.innerHeight, 0.1, 320);
      var currentScale = 6.2;
      var DEFAULT_CAM = { yaw: 0.92, pitch: 0.20, dist: currentScale * 4.75 };
      var camState = { yaw: DEFAULT_CAM.yaw, pitch: DEFAULT_CAM.pitch, dist: DEFAULT_CAM.dist, target: new THREE.Vector3(0, -0.12, 0) };

      function updateCamera() {
        markActive();
        camera.position.set(
          camState.target.x + camState.dist * Math.cos(camState.pitch) * Math.sin(camState.yaw),
          camState.target.y + camState.dist * Math.sin(camState.pitch),
          camState.target.z + camState.dist * Math.cos(camState.pitch) * Math.cos(camState.yaw)
        );
        camera.lookAt(camState.target);
      }
      function getZoomBounds() {
        return {
          minD: Math.max(2.2, currentScale * 0.45),
          maxD: Math.max(24.0, currentScale * 10.0),
        };
      }
      function getZoomNorm() {
        var b = getZoomBounds();
        var num = Math.log(Math.max(b.minD, camState.dist) / b.minD);
        var den = Math.log(b.maxD / b.minD);
        return den > 0.0001 ? Math.max(0.0, Math.min(1.0, num / den)) : 0.5;
      }
      function setZoomNorm(norm01) {
        var t = Math.max(0.0, Math.min(1.0, Number(norm01) || 0));
        var b = getZoomBounds();
        camState.dist = b.minD * Math.pow(b.maxD / b.minD, t);
        updateCamera();
        if (callbacks.onZoomChange) callbacks.onZoomChange(t);
      }
      updateCamera();

      var worldGroup = new THREE.Group();
      scene.add(worldGroup);

      var brainShell = buildAnatomicalBrain(worldGroup);
      brainShell.group.scale.setScalar(currentScale);

      var neuronGroup = new THREE.Group();
      worldGroup.add(neuronGroup);

      var beamGroup = new THREE.Group();
      worldGroup.add(beamGroup);
      var activeBeams = [];

      var teamConduitGroup = new THREE.Group();
      worldGroup.add(teamConduitGroup);
      var teamConduits = [];

      var retraceGroup = new THREE.Group();
      worldGroup.add(retraceGroup);
      var retraceCtrl = null;

      var teamRig = buildResearchTeam(worldGroup);

      var settings = { autoRotate: true, rotateSpeed: 0.08, showLabels: true, showEdges: true, showCortex: true, showTeam: true, showBoss: true, showInterns: true };
      var layoutMode = "brain";
      var layoutTransitioning = false;
      var nodes = [];
      var nodeById = {};
      var nodeByUid = {};
      var nodesByRawId = {};
      var lastEdges = [];
      var hasInitializedCamera = false;
      var neuronBaseGeo = createBiologicalNeuronGeometry();
      var neuronMat = FG.synapse.createNeuronMaterial();
      var instMesh = null;
      var haloMesh = null;
      var instAttrColor = null, instAttrFire = null, instAttrFireColor = null, instAttrFrozen = null, instAttrPhase = null;
      var tractLines = null;
      var tractMat = FG.synapse.createAxonTubeMaterial();
      var tractEntries = [];
      var adjByNodeId = {};
      var activeFilter = function () { return true; };
      var collisionsOnly = false;
      var enabledEdgeTypes = {
        contradicts: true,
        collides_at_limit: true,
        incompatible_parameterization: true,
        caveat_for: true,
        supports: true,
        causal: true,
        associative: true,
      };
      var solidStrings = false;
      var boltSeqStart = 0;
      var autoResetAt = 0.0;

      var fireMap = {};
      var litNodeMap = {};
      var retraceGlowMap = {};
      var hasRetraceGlows = false;
      var retraceDimOverride = null;
      var searchFocusActive = false;
      var cortexDimCurrent = 1.0;
      var cortexDimTarget = 1.0;
      var pendingTimeouts = [];

      var clock = new THREE.Clock();
      var vrCtrl = FG.vr ? FG.vr.attach(renderer, scene, camera, pickFromRay, {
        worldGroup: worldGroup,
        getScale: function () { return currentScale; },
        getState: function () {
          return {
            layoutMode: layoutMode,
            showCortex: settings.showCortex !== false,
            showEdges: settings.showEdges !== false,
            showTeam: settings.showTeam !== false,
            showBoss: settings.showBoss !== false,
            showInterns: settings.showInterns !== false,
          };
        },
        toggleLayout: function () {
          var next = layoutMode === "brain" ? "semantic" : "brain";
          layoutMode = next;
          if (nodes.length) {
            layoutTransitioning = true;
            rebuildTractsForMode(next);
          }
          var bl = document.getElementById("btnLayout");
          if (bl) bl.textContent = next === "brain" ? "Brain Atlas" : "Semantic 3D";
          return next;
        },
        toggleCortex: function () {
          settings.showCortex = !settings.showCortex;
          return settings.showCortex;
        },
        toggleEdges: function () {
          settings.showEdges = !settings.showEdges;
          return settings.showEdges;
        },
        toggleTeam: function () {
          settings.showTeam = settings.showTeam === false ? true : false;
          return settings.showTeam;
        },
        restoreEnv: function () {
          scene.background = new THREE.Color(0x030611);
          scene.fog = new THREE.FogExp2(0x030611, 0.012 * (6.2 / currentScale));
          renderer.setClearAlpha(1);
        },
        getRetrace: function () { return retraceCtrl; },
      }) : null;

      var drag = null;
      var moved = false;
      var raycaster = new THREE.Raycaster();
      var mouse = new THREE.Vector2();
      var camRight = new THREE.Vector3();
      var camUp = new THREE.Vector3();
      var camFwd = new THREE.Vector3();
      var zoomPlane = new THREE.Plane();
      var zoomHitPt = new THREE.Vector3();

      canvas.addEventListener("mousedown", function (e) {
        if (e.button === 1) e.preventDefault();
      });
      canvas.addEventListener("auxclick", function (e) {
        if (e.button === 1) e.preventDefault();
      });
      canvas.addEventListener("dblclick", function () {
        if (retraceCtrl && retraceCtrl.isDrivingDesktopCamera && retraceCtrl.isDrivingDesktopCamera() && retraceCtrl.recenterViewOffset) {
          retraceCtrl.recenterViewOffset();
        }
      });

      canvas.addEventListener("pointerdown", function (e) {
        markActive();
        if (e.button === 1) e.preventDefault();
        var mode = (e.button === 1 || (e.button === 0 && e.shiftKey)) ? "pan" : "orbit";
        drag = { x: e.clientX, y: e.clientY, button: e.button, mode: mode };
        moved = false;
      });
      window.addEventListener("pointermove", function (e) {
        if (drag) {
          markActive();
          var dx = e.clientX - drag.x;
          var dy = e.clientY - drag.y;
          if (Math.abs(dx) + Math.abs(dy) > 3) moved = true;
          drag.x = e.clientX; drag.y = e.clientY;
          if (retraceCtrl && retraceCtrl.isDrivingDesktopCamera && retraceCtrl.isDrivingDesktopCamera()) {
            if (drag.mode === "pan") {
              if (retraceCtrl.addPanOffset) retraceCtrl.addPanOffset(dx, dy);
            } else if (retraceCtrl.addLookOffset) {
              retraceCtrl.addLookOffset(dx, dy);
            }
          } else if (drag.mode === "pan") {
            camera.updateMatrixWorld(true);
            camRight.setFromMatrixColumn(camera.matrixWorld, 0).normalize();
            camUp.setFromMatrixColumn(camera.matrixWorld, 1).normalize();
            var panScale = (2.0 * camState.dist * Math.tan((camera.fov * Math.PI) / 360.0)) / Math.max(1, window.innerHeight);
            camState.target.addScaledVector(camRight, -dx * panScale);
            camState.target.addScaledVector(camUp, dy * panScale);
            var maxPan = currentScale * 4.0;
            if (camState.target.length() > maxPan) camState.target.setLength(maxPan);
            updateCamera();
          } else {
            camState.yaw -= dx * 0.006;
            camState.pitch = Math.max(-1.35, Math.min(1.35, camState.pitch + dy * 0.006));
            updateCamera();
          }
        } else if (!drag && e.target === canvas) {
          mouse.x = (e.clientX / window.innerWidth) * 2 - 1;
          mouse.y = -(e.clientY / window.innerHeight) * 2 + 1;
          raycaster.setFromCamera(mouse, camera);
          var hits = instMesh ? raycaster.intersectObject(instMesh) : [];
          if (hits.length && nodes[hits[0].instanceId] && nodes[hits[0].instanceId].visible) {
            if (callbacks.onHover) callbacks.onHover(nodes[hits[0].instanceId], e.clientX, e.clientY);
          } else if (settings.showTeam !== false && (settings.showBoss !== false || settings.showInterns !== false) && layoutMode === "brain" && callbacks.onHoverTeam) {
            var visibleHitMeshes = teamRig.hitMeshes.filter(function (m) {
              return m.parent && m.parent.visible;
            });
            var th = raycaster.intersectObjects(visibleHitMeshes, false);
            if (th.length && th[0].object.userData.teamMember) {
              callbacks.onHoverTeam(th[0].object.userData.teamMember, e.clientX, e.clientY);
            } else {
              if (callbacks.onHover) callbacks.onHover(null, e.clientX, e.clientY);
            }
          } else {
            if (callbacks.onHover) callbacks.onHover(null, e.clientX, e.clientY);
          }
        }
      });
      window.addEventListener("pointerup", function (e) {
        if (drag && !moved && drag.button === 0 && instMesh) {
          mouse.x = (e.clientX / window.innerWidth) * 2 - 1;
          mouse.y = -(e.clientY / window.innerHeight) * 2 + 1;
          raycaster.setFromCamera(mouse, camera);
          pickFromRay(raycaster);
        }
        drag = null;
      });
      canvas.addEventListener("wheel", function (e) {
        markActive();
        e.preventDefault();
        if (retraceCtrl && retraceCtrl.isDrivingDesktopCamera && retraceCtrl.isDrivingDesktopCamera()) {
          if (retraceCtrl.nudgeBackoff) retraceCtrl.nudgeBackoff(e.deltaY);
          return;
        }
        mouse.x = (e.clientX / window.innerWidth) * 2 - 1;
        mouse.y = -(e.clientY / window.innerHeight) * 2 + 1;
        raycaster.setFromCamera(mouse, camera);

        var pivot = null;
        var hits = instMesh ? raycaster.intersectObject(instMesh) : [];
        if (hits.length && nodes[hits[0].instanceId] && nodes[hits[0].instanceId].visible) {
          pivot = hits[0].point.clone();
        } else {
          camera.getWorldDirection(camFwd);
          zoomPlane.setFromNormalAndCoplanarPoint(camFwd, camState.target);
          if (raycaster.ray.intersectPlane(zoomPlane, zoomHitPt)) {
            pivot = zoomHitPt.clone();
          }
        }

        var b = getZoomBounds();
        var oldDist = camState.dist;
        var newDist = Math.max(b.minD, Math.min(b.maxD, oldDist * Math.exp(e.deltaY * 0.0012)));
        var ratio = newDist / Math.max(0.0001, oldDist);
        if (pivot) {
          camState.target.lerp(pivot, 1.0 - ratio);
          var maxPan = currentScale * 4.0;
          if (camState.target.length() > maxPan) camState.target.setLength(maxPan);
        }
        camState.dist = newDist;
        updateCamera();
        if (callbacks.onZoomChange) callbacks.onZoomChange(getZoomNorm());
      }, { passive: false });

      function pickFromRay(rc) {
        if (!instMesh) return;
        var hits = rc.intersectObject(instMesh);
        if (hits.length) {
          var n = nodes[hits[0].instanceId];
          if (n && n.visible && callbacks.onSelect) {
            callbacks.onSelect(n);
            if (vrCtrl) vrCtrl.showPopup(n.item.title, n.item.snippet || n.item.text || "", n.item.brain_region, n.item.kind);
          }
        }
      }

      function clearBeams() {
        while (pendingTimeouts.length) clearTimeout(pendingTimeouts.pop());
        while (beamGroup.children.length) {
          var ch = beamGroup.children[0];
          beamGroup.remove(ch);
          if (ch.geometry) ch.geometry.dispose();
          if (ch.material) ch.material.dispose();
        }
        activeBeams = [];
      }

      function addBeam(startPos, endPos, colorHex, startTime, duration, fadeStart) {
        var fEnd = fadeStart != null ? fadeStart : (startTime + duration);
        var b = createStreakTubeMesh(startPos, endPos, colorHex, startTime, duration, currentScale, 1.15, fEnd, 0.0);
        beamGroup.add(b.mesh);
        activeBeams.push({ mesh: b.mesh, mat: b.mat, expiresAt: fEnd + 2.05 });
      }

      function scheduleAutoReset(atTime) {
        autoResetAt = Math.max(autoResetAt, atTime);
      }

      function resetAllFiringVisuals() {
        autoResetAt = 0.0;
        boltSeqStart = 0;
        clearBeams();
        searchFocusActive = false;
        litNodeMap = {};
        fireMap = {};
        cortexDimTarget = 1.0;
        tractMat.uniforms.uSearchFocus.value = 0.0;
        neuronMat.uniforms.uSearchFocus.value = 0.0;

        if (tractLines) {
          var g = tractLines.geometry;
          var aLit = g.attributes.aLit;
          var aStart = g.attributes.aPulseStart;
          var aFade = g.attributes.aFadeStart;
          for (var i = 0; i < aLit.count; i++) {
            aLit.setX(i, 0.0);
            if (aStart) aStart.setX(i, -1.0);
            if (aFade) aFade.setX(i, -1.0);
          }
          aLit.needsUpdate = true;
          if (aStart) aStart.needsUpdate = true;
          if (aFade) aFade.needsUpdate = true;
        }

        if (instMesh && instAttrFrozen && instAttrFire) {
          var rd = new THREE.Object3D();
          for (var j = 0; j < nodes.length; j++) {
            var nd = nodes[j];
            instAttrFrozen.setX(j, 0.0);
            instAttrFire.setX(j, 0.0);
            var sc = nd.visible ? nd.radius : 0.0001;
            rd.position.copy(nd.pos);
            rd.quaternion.copy(nd.quat);
            rd.scale.setScalar(sc);
            rd.updateMatrix();
            instMesh.setMatrixAt(j, rd.matrix);
            if (haloMesh) {
              rd.scale.setScalar(nd.visible ? sc * 0.95 : 0.0001);
              rd.updateMatrix();
              haloMesh.setMatrixAt(j, rd.matrix);
              haloMesh.setColorAt(j, nd.baseColor);
            }
          }
          instAttrFrozen.needsUpdate = true;
          instAttrFire.needsUpdate = true;
          instMesh.instanceMatrix.needsUpdate = true;
          if (haloMesh) {
            haloMesh.instanceMatrix.needsUpdate = true;
            if (haloMesh.instanceColor) haloMesh.instanceColor.needsUpdate = true;
          }
        }

        Object.keys(teamRig.members).forEach(function (k) {
          teamRig.members[k].activeUntil = 0.0;
        });

        if (callbacks.onFiringIdle) callbacks.onFiringIdle();
      }

      function pulseTract(tractIdx, forward, colorHex, startTime, duration, fadeStart) {
        if (!tractLines) return;
        var tr = tractEntries[tractIdx];
        if (!tr) return;
        var g = tractLines.geometry;
        var aStart = g.attributes.aPulseStart;
        var aDur = g.attributes.aPulseDur;
        var aFade = g.attributes.aFadeStart;
        var aDir = g.attributes.aPulseDir;
        var aCol = g.attributes.aPulseColor;
        var c = new THREE.Color(colorHex || "#38bdf8");
        var dirVal = forward ? 1.0 : -1.0;
        var fVal = fadeStart != null ? fadeStart : (startTime + duration);

        for (var v = tr.startVert; v < tr.startVert + tr.vertCount; v++) {
          aStart.setX(v, startTime);
          aDur.setX(v, duration);
          if (aFade) aFade.setX(v, fVal);
          aDir.setX(v, dirVal);
          aCol.setXYZ(v, c.r, c.g, c.b);
        }
        aStart.needsUpdate = true;
        aDur.needsUpdate = true;
        if (aFade) aFade.needsUpdate = true;
        aDir.needsUpdate = true;
        aCol.needsUpdate = true;
      }

      function clearTeamConduits() {
        while (teamConduitGroup.children.length) {
          var ch = teamConduitGroup.children[0];
          teamConduitGroup.remove(ch);
          if (ch.geometry) ch.geometry.dispose();
          if (ch.material) ch.material.dispose();
        }
        teamConduits = [];
      }

      function rebuildTeamConduits(hubByRegion) {
        clearTeamConduits();
        Object.keys(teamRig.members).forEach(function (k) {
          var m = teamRig.members[k];
          var regKey = m.spec.targetRegion || "hippocampus";
          var hubNode = hubByRegion && hubByRegion[regKey];
          var dstPos;
          if (hubNode) {
            dstPos = hubNode.pos.clone();
          } else {
            var rc = (REGIONS[regKey] || REGIONS.hippocampus).center;
            dstPos = new THREE.Vector3(rc[0] * currentScale, rc[1] * currentScale, rc[2] * currentScale);
          }
          var b = createStreakTubeMesh(m.worldAnchor, dstPos, m.spec.color, -1.0, 0.70, currentScale, 0.72);
          b.mat.uniforms.uBaseOpacity.value = 0.14;
          var aLit = b.mesh.geometry.attributes.aLit;
          for (var i = 0; i < aLit.count; i++) aLit.setX(i, 0.0);
          aLit.needsUpdate = true;
          teamConduitGroup.add(b.mesh);
          teamConduits.push({ key: k, mesh: b.mesh, mat: b.mat, litState: 0.0 });
        });
      }

      function rebuildTractsForMode(mode) {
        if (tractLines) {
          neuronGroup.remove(tractLines);
          tractLines.geometry.dispose();
          tractLines = null;
        }
        if (!nodes.length) {
          tractEntries = [];
          adjByNodeId = {};
          return null;
        }
        var tubeNet = buildMergedAxonTubes(lastEdges, nodes, nodeById, currentScale, mode === "semantic", collisionsOnly, enabledEdgeTypes);
        tractEntries = tubeNet.entries;
        adjByNodeId = tubeNet.adj;
        if (tubeNet.geometry) {
          tractLines = new THREE.Mesh(tubeNet.geometry, tractMat);
          tractLines.visible = settings.showEdges && !layoutTransitioning;
          neuronGroup.add(tractLines);
        }
        return tubeNet;
      }

      function resolveNodesForId(id) {
        if (id == null) return [];
        if (nodeById[id]) return [nodeById[id]];
        var raw = Math.abs(Number(id)) % 1000000000;
        return nodesByRawId[raw] || [];
      }

      var prevPosById = {};
      var prevProvById = {};

      function rebuildGeometry(data, opts) {
        for (var pi = 0; pi < nodes.length; pi++) {
          var pn = nodes[pi];
          if (pn && pn.item) {
            prevPosById[pn.item.id] = pn.pos.clone();
            prevProvById[pn.item.id] = !!pn.isProvisionalResearch;
          }
        }
        clearBeams();
        autoResetAt = 0.0;
        boltSeqStart = 0;
        clearTeamConduits();
        layoutTransitioning = false;
        if (instMesh) { neuronGroup.remove(instMesh); instMesh.geometry.dispose(); instMesh = null; }
        if (haloMesh) { neuronGroup.remove(haloMesh); haloMesh.geometry.dispose(); haloMesh.material.dispose(); haloMesh = null; }
        if (tractLines) { neuronGroup.remove(tractLines); tractLines.geometry.dispose(); tractLines = null; }

        var items = data.items || [];
        lastEdges = data.edges || [];
        nodes = [];
        nodeById = {};
        nodeByUid = {};
        nodesByRawId = {};
        fireMap = {};
        litNodeMap = {};
        retraceGlowMap = {};
        hasRetraceGlows = false;
        retraceDimOverride = null;
        var count = Math.min(items.length, 20000);

        currentScale = computeBrainScale(count);
        brainShell.group.scale.setScalar(currentScale);
        DEFAULT_CAM.dist = currentScale * 4.75;
        if (!(opts && opts.preserveCamera && hasInitializedCamera)) {
          camState.dist = DEFAULT_CAM.dist;
          hasInitializedCamera = true;
        } else {
          var zb = getZoomBounds();
          camState.dist = Math.max(zb.minD, Math.min(zb.maxD, camState.dist));
        }
        camera.far = Math.max(320, currentScale * 18);
        camera.updateProjectionMatrix();
        scene.fog.density = 0.012 * (6.2 / currentScale);
        teamRig.layout(currentScale, settings.showLabels);
        updateCamera();
        if (callbacks.onZoomChange) callbacks.onZoomChange(getZoomNorm());

        if (count === 0) return;

        var brainPositions = computeRegionPositions(items.slice(0, count), currentScale);
        var semanticPositions = computeSemanticPositions(items.slice(0, count), currentScale);
        var nScaleBase = Math.max(0.46, Math.min(0.88, 0.56 * Math.pow(currentScale / 6.8, 0.42)));

        var nGeo = neuronBaseGeo.clone();
        var colArr = new Float32Array(count * 3);
        var fireArr = new Float32Array(count);
        var fireColArr = new Float32Array(count * 3);
        var frozenArr = new Float32Array(count);
        var phaseArr = new Float32Array(count);

        instAttrColor = new THREE.InstancedBufferAttribute(colArr, 3);
        instAttrFire = new THREE.InstancedBufferAttribute(fireArr, 1);
        instAttrFireColor = new THREE.InstancedBufferAttribute(fireColArr, 3);
        instAttrFrozen = new THREE.InstancedBufferAttribute(frozenArr, 1);
        instAttrPhase = new THREE.InstancedBufferAttribute(phaseArr, 1);

        nGeo.setAttribute("aColor", instAttrColor);
        nGeo.setAttribute("aFire", instAttrFire);
        nGeo.setAttribute("aFireColor", instAttrFireColor);
        nGeo.setAttribute("aFrozen", instAttrFrozen);
        nGeo.setAttribute("aPhase", instAttrPhase);

        instMesh = new THREE.InstancedMesh(nGeo, neuronMat, count);
        instMesh.instanceMatrix.setUsage(THREE.DynamicDrawUsage);

        var hGeo = new THREE.SphereGeometry(0.32, 10, 8);
        var hMat = new THREE.MeshBasicMaterial({
          color: 0xffffff,
          transparent: true,
          opacity: 0.13,
          blending: THREE.AdditiveBlending,
          depthWrite: false,
        });
        haloMesh = new THREE.InstancedMesh(hGeo, hMat, count);
        haloMesh.instanceMatrix.setUsage(THREE.DynamicDrawUsage);

        var dummy = new THREE.Object3D();
        var euler = new THREE.Euler();

        for (var i = 0; i < count; i++) {
          var it = items[i];
          var bp = brainPositions[i];
          var sp = semanticPositions[i];
          var reg = REGIONS[it.brain_region] || REGIONS.hippocampus;
          var baseCol = new THREE.Color(reg.color);
          var radius = (it.pinned ? 1.28 : (it.lesson_stage === "graduated" ? 1.20 : 0.92)) * nScaleBase;
          if (it.ephemeral) radius = 1.16 * nScaleBase;

          euler.set(hash01(it.id * 31) * 6.28, hash01(it.id * 37) * 6.28, hash01(it.id * 41) * 6.28);
          var quat = new THREE.Quaternion().setFromEuler(euler);

          var isProvisional = isProvisionalResearchItem(it);
          if (isProvisional) {
            baseCol = baseCol.clone().multiplyScalar(0.86);
            radius *= 0.88;
          }
          var targetPos0 = (layoutMode === "semantic" ? sp : bp);
          var startPos = (prevPosById[it.id] && prevProvById[it.id] && !isProvisional)
            ? prevPosById[it.id].clone()
            : targetPos0.clone();
          var node = {
            idx: i,
            item: it,
            brainPos: bp,
            semPos: sp,
            pos: startPos,
            quat: quat,
            baseColor: baseCol,
            radius: radius,
            visible: true,
            isProvisionalResearch: isProvisional,
            scoreBreakdown: null,
          };
          nodes.push(node);
          nodeById[it.id] = node;
          if (it.uid) nodeByUid[it.uid] = node;
          var rawKey = Math.abs(Number(it.id)) % 1000000000;
          if (!nodesByRawId[rawKey]) nodesByRawId[rawKey] = [];
          nodesByRawId[rawKey].push(node);

          dummy.position.copy(node.pos);
          dummy.quaternion.copy(quat);
          dummy.scale.setScalar(radius);
          dummy.updateMatrix();
          instMesh.setMatrixAt(i, dummy.matrix);

          dummy.scale.setScalar(radius * 0.95);
          dummy.updateMatrix();
          haloMesh.setMatrixAt(i, dummy.matrix);
          haloMesh.setColorAt(i, baseCol);

          colArr[i * 3] = baseCol.r; colArr[i * 3 + 1] = baseCol.g; colArr[i * 3 + 2] = baseCol.b;
          fireArr[i] = 0.0;
          fireColArr[i * 3] = baseCol.r; fireColArr[i * 3 + 1] = baseCol.g; fireColArr[i * 3 + 2] = baseCol.b;
          frozenArr[i] = searchFocusActive ? 1.0 : 0.0;
          phaseArr[i] = hash01(it.id * 19) * 6.28;
        }

        instMesh.instanceMatrix.needsUpdate = true;
        haloMesh.instanceMatrix.needsUpdate = true;
        if (haloMesh.instanceColor) haloMesh.instanceColor.needsUpdate = true;
        instAttrColor.needsUpdate = true;
        instAttrFire.needsUpdate = true;
        instAttrFireColor.needsUpdate = true;
        instAttrFrozen.needsUpdate = true;
        neuronGroup.add(instMesh);
        neuronGroup.add(haloMesh);

        // Merged Fully Connected Translucent 3D Axon Tubes + Team-to-Lobe Conduits
        var tubeNet = rebuildTractsForMode(layoutMode);
        rebuildTeamConduits(tubeNet ? tubeNet.hubByRegion : null);
        if (retraceCtrl && retraceCtrl.onGraphRebuilt) retraceCtrl.onGraphRebuilt();
      }

      var dummyTick = new THREE.Object3D();
      var tmpColor = new THREE.Color();
      var provisionalHaloColor = new THREE.Color("#38bdf8");
      var provisionalVioletColor = new THREE.Color("#a855f7");
      var lastInteractionMs = performance.now();
      var lastIdleRenderMs = 0;

      function markActive() {
        lastInteractionMs = performance.now();
      }

      function renderLoop() {
        if (document.hidden || contextLost) return;
        var nowMs = performance.now();
        var dt = clock.getDelta();
        var elapsed = clock.elapsedTime;
        var hasFires = Object.keys(fireMap).length > 0 || activeBeams.length > 0;
        var effCortexPre = retraceDimOverride != null ? retraceDimOverride : cortexDimTarget;
        var ridingDesktopPre = !!(retraceCtrl && retraceCtrl.isDrivingDesktopCamera && retraceCtrl.isDrivingDesktopCamera());
        var isIdleWindow = !renderer.xr.isPresenting
          && !settings.autoRotate
          && !layoutTransitioning
          && !drag
          && !searchFocusActive
          && !hasRetraceGlows
          && !ridingDesktopPre
          && !hasFires
          && Math.abs(effCortexPre - cortexDimCurrent) < 0.005
          && (nowMs - lastInteractionMs > 4000);
        if (isIdleWindow && (nowMs - lastIdleRenderMs < 1000)) {
          return;
        }
        lastIdleRenderMs = nowMs;
        tractMat.uniforms.uTime.value = elapsed;
        neuronMat.uniforms.uTime.value = elapsed;
        for (var bm = activeBeams.length - 1; bm >= 0; bm--) {
          var ab = activeBeams[bm];
          if (elapsed >= ab.expiresAt) {
            beamGroup.remove(ab.mesh);
            if (ab.mesh.geometry) ab.mesh.geometry.dispose();
            if (ab.mat) ab.mat.dispose();
            activeBeams.splice(bm, 1);
          } else {
            ab.mat.uniforms.uTime.value = elapsed;
          }
        }
        if (autoResetAt > 0.0 && elapsed >= autoResetAt && !hasRetraceGlows) {
          resetAllFiringVisuals();
        }

        // Smoothly lerp cortex shell opacity dim during search focus or retrace ride
        var effCortexTarget = retraceDimOverride != null ? retraceDimOverride : cortexDimTarget;
        var dimAlpha = 1.0 - Math.exp(-6.0 * Math.min(0.05, dt || 0.016));
        cortexDimCurrent += (effCortexTarget - cortexDimCurrent) * dimAlpha;
        brainShell.setDimFactor(cortexDimCurrent);

        var ridingDesktop = !!(retraceCtrl && retraceCtrl.isDrivingDesktopCamera && retraceCtrl.isDrivingDesktopCamera());
        if (settings.autoRotate && !drag && !searchFocusActive && !renderer.xr.isPresenting && !ridingDesktop) {
          camState.yaw += settings.rotateSpeed * dt;
          updateCamera();
        }
        brainShell.group.visible = settings.showCortex !== false && layoutMode === "brain";
        if (tractLines) tractLines.visible = settings.showEdges && !layoutTransitioning;
        var bossVisible = settings.showTeam !== false && settings.showBoss !== false && layoutMode === "brain";
        var internsVisible = settings.showTeam !== false && settings.showInterns !== false && layoutMode === "brain";
        teamRig.group.visible = bossVisible || internsVisible;
        Object.keys(teamRig.members).forEach(function (k) {
          teamRig.members[k].group.visible = (k === "researcher") ? bossVisible : internsVisible;
        });
        teamConduitGroup.visible = (bossVisible || internsVisible) && settings.showEdges && layoutMode === "brain";
        teamConduits.forEach(function (c) {
          c.mesh.visible = (c.key === "researcher") ? bossVisible : internsVisible;
        });

        // Advance Retrace BEFORE neuron instanced updates so neuron bioluminescence updates with zero lag
        if (retraceCtrl && retraceCtrl.update) retraceCtrl.update(dt, elapsed);

        // Animate Research Team hologram pulses & update persistent conduits
        Object.keys(teamRig.members).forEach(function (k) {
          var m = teamRig.members[k];
          m.holoMat.uniforms.uTime.value = elapsed;
          var activeAmt = m.activeUntil > elapsed ? Math.min(1.0, (m.activeUntil - elapsed) / 1.4) : 0.0;
          m.holoMat.uniforms.uActive.value = activeAmt;
          m.ringMat.opacity = 0.28 + activeAmt * 0.65;
        });
        for (var tc = 0; tc < teamConduits.length; tc++) {
          var cItem = teamConduits[tc];
          cItem.mat.uniforms.uTime.value = elapsed;
          cItem.mat.uniforms.uSearchFocus.value = searchFocusActive ? 1.0 : 0.0;
          var tm = teamRig.members[cItem.key];
          var wantLit = (tm && tm.activeUntil > elapsed) ? 1.0 : 0.0;
          if (cItem.litState !== wantLit) {
            cItem.litState = wantLit;
            var aLitC = cItem.mesh.geometry.attributes.aLit;
            for (var li = 0; li < aLitC.count; li++) aLitC.setX(li, wantLit);
            aLitC.needsUpdate = true;
          }
        }

        if (instMesh) {
          var dirtyMatrix = false;
          var dirtyFire = false;
          var dirtyFrozen = false;
          var dirtyHalo = false;
          var maxMoveSq = 0.0;

          for (var i = 0; i < nodes.length; i++) {
            var n = nodes[i];
            var targetPos = layoutMode === "brain" ? n.brainPos : n.semPos;
            var posMoved = false;
            var moveDistSq = !searchFocusActive ? n.pos.distanceToSquared(targetPos) : 0.0;
            if (moveDistSq > 0.0005) {
              n.pos.lerp(targetPos, 0.14);
              posMoved = true;
              dirtyMatrix = true;
              if (moveDistSq > maxMoveSq) maxMoveSq = moveDistSq;
            }

            var rg = retraceGlowMap[n.item.id];
            var rgInt = (rg && rg.intensity > 0.005) ? rg.intensity : 0.0;
            var isLit = hasRetraceGlows ? (rgInt > 0.005) : (!searchFocusActive || !!litNodeMap[n.item.id]);
            var wantFrozen = (searchFocusActive && !isLit) ? 1.0 : 0.0;
            if (Math.abs(instAttrFrozen.getX(i) - wantFrozen) > 0.01) {
              instAttrFrozen.setX(i, wantFrozen);
              dirtyFrozen = true;
              dirtyMatrix = true;
            }

            var fire = fireMap[n.item.id];
            var boost = 0.0;
            var fireScale = 0.0;
            if (hasRetraceGlows) {
              if (rgInt > 0.005) {
                var isFinalist = !!(rg && rg.finalist);
                fireScale = rgInt;
                boost = isFinalist ? (rgInt * 0.92) : (rgInt * 0.25);
                instAttrFireColor.setXYZ(i, rg.color.r, rg.color.g, rg.color.b);
                dirtyFire = true;
                dirtyMatrix = true;
                dirtyHalo = true;
              }
            } else if (fire) {
              var stT = fire.startT != null ? fire.startT : fire.t;
              var holdT = fire.holdUntil != null ? fire.holdUntil : stT;
              var fadeDur = fire.fadeDur != null ? fire.fadeDur : 2.0;
              if (elapsed < stT) {
                boost = 0.0;
              } else if (elapsed <= holdT) {
                boost = 1.0;
                fireScale = 1.0;
                dirtyMatrix = true;
                dirtyFire = true;
                dirtyHalo = true;
              } else if (elapsed <= holdT + fadeDur) {
                boost = Math.pow(Math.max(0.0, 1.0 - (elapsed - holdT) / fadeDur), 1.4);
                fireScale = boost;
                dirtyMatrix = true;
                dirtyFire = true;
                dirtyHalo = true;
              } else {
                delete fireMap[n.item.id];
                dirtyMatrix = true;
                dirtyFire = true;
                dirtyHalo = true;
              }
            } else if (searchFocusActive && isLit) {
              fireScale = 0.35;
            } else if (n.isProvisionalResearch && n.visible && wantFrozen < 0.5) {
              var pulseWave = 0.22 + 0.22 * Math.sin(elapsed * 2.6 + i * 0.7);
              fireScale = pulseWave * 0.45;
              dirtyHalo = true;
              dirtyMatrix = true;
            }

            if (Math.abs(instAttrFire.getX(i) - fireScale) > 0.01) {
              instAttrFire.setX(i, fireScale);
              dirtyFire = true;
            }

            if (dirtyMatrix || posMoved) {
              var sc = !n.visible ? 0.0001 : (wantFrozen > 0.5 ? n.radius * 0.85 : n.radius * (1.0 + boost * 0.72));
              dummyTick.position.copy(n.pos);
              dummyTick.quaternion.copy(n.quat);
              dummyTick.scale.setScalar(sc);
              dummyTick.updateMatrix();
              instMesh.setMatrixAt(i, dummyTick.matrix);

              if (haloMesh) {
                var provHaloBoost = (n.isProvisionalResearch && !fire && !hasRetraceGlows) ? (0.45 + fireScale * 2.6) : 0.0;
                var hMul = (hasRetraceGlows && rgInt > 0.005)
                  ? (rg.finalist ? (0.85 + rgInt * 1.65) : (0.55 + rgInt * 0.80))
                  : (0.95 + boost * 1.1 + provHaloBoost);
                var hsc = (!n.visible || wantFrozen > 0.5) ? 0.0001 : sc * hMul;
                dummyTick.scale.setScalar(hsc);
                dummyTick.updateMatrix();
                haloMesh.setMatrixAt(i, dummyTick.matrix);
              }
            }
            if (dirtyHalo && haloMesh) {
              if (rgInt > 0.005) {
                tmpColor.copy(n.baseColor).lerp(rg.color, Math.min(1.0, rgInt * 1.15));
                tmpColor.multiplyScalar(0.35 + 0.65 * rgInt);
              } else if (fire) {
                tmpColor.copy(n.baseColor).lerp(fire.color, Math.max(boost, fireScale));
              } else if (n.isProvisionalResearch) {
                var breath = 0.5 + 0.5 * Math.sin(elapsed * 1.8 + i * 0.9);
                tmpColor.copy(provisionalHaloColor).lerp(provisionalVioletColor, breath * 0.65);
              } else {
                tmpColor.copy(n.baseColor);
              }
              haloMesh.setColorAt(i, tmpColor);
            }
          }

          if (dirtyMatrix) {
            instMesh.instanceMatrix.needsUpdate = true;
            if (haloMesh) haloMesh.instanceMatrix.needsUpdate = true;
          }
          if (dirtyFire) {
            instAttrFire.needsUpdate = true;
            instAttrFireColor.needsUpdate = true;
          }
          if (dirtyFrozen) instAttrFrozen.needsUpdate = true;
          if (dirtyHalo && haloMesh && haloMesh.instanceColor) haloMesh.instanceColor.needsUpdate = true;
          if (layoutTransitioning && maxMoveSq < 0.04) layoutTransitioning = false;
        }

        if (vrCtrl) vrCtrl.update(dt);
        worldGroup.updateMatrixWorld(true);
        camera.updateMatrixWorld(true);
        if (retraceCtrl && retraceCtrl.syncBillboards) retraceCtrl.syncBillboards(elapsed);
        renderer.render(scene, camera);
      }

      function lightNodeNowOrLater(id, colorHex, delaySec, scoresMap, holdUntilTime, fadeDur) {
        markActive();
        var resolved = resolveNodesForId(id);
        if (!resolved.length) return;
        var fireTime = clock.elapsedTime + (delaySec || 0.0);
        var holdUntil = holdUntilTime != null ? holdUntilTime : fireTime;
        var c = new THREE.Color(colorHex || "#38bdf8");
        resolved.forEach(function (n) {
          var nid = n.item.id;
          litNodeMap[nid] = true;
          fireMap[nid] = { startT: fireTime, holdUntil: holdUntil, fadeDur: fadeDur != null ? fadeDur : 2.0, color: c };
          if (instAttrFireColor) instAttrFireColor.setXYZ(n.idx, c.r, c.g, c.b);
          if (scoresMap) {
            if (scoresMap[id]) n.scoreBreakdown = scoresMap[id];
            else if (scoresMap[nid]) n.scoreBreakdown = scoresMap[nid];
          }
        });
        if (instAttrFireColor) instAttrFireColor.needsUpdate = true;
      }

      function firePathBoltImpl(orderedIds, colorHex) {
        var resolvedPath = [];
        var seen = {};
        (orderedIds || []).forEach(function (id) {
          var nd = resolveNodesForId(id)[0];
          if (nd && !seen[nd.item.id]) {
            seen[nd.item.id] = true;
            resolvedPath.push(nd);
          }
        });
        if (!resolvedPath.length) return;
        var nowT = clock.elapsedTime;
        var travelDur = 2.0;
        var boltEnd = nowT + travelDur;
        var col = colorHex || "#38bdf8";
        scheduleAutoReset(nowT + 5.0);
        if (resolvedPath.length === 1) {
          lightNodeNowOrLater(resolvedPath[0].item.id, col, 0.0, null, boltEnd, 2.0);
          return;
        }
        var hops = resolvedPath.length - 1;
        var segDur = travelDur / hops;
        for (var i = 0; i < resolvedPath.length; i++) {
          var arriveDelay = (i / hops) * travelDur;
          lightNodeNowOrLater(resolvedPath[i].item.id, col, arriveDelay, null, boltEnd, 2.0);
          if (i < hops) {
            var a = resolvedPath[i];
            var b = resolvedPath[i + 1];
            var segStart = nowT + arriveDelay;
            var foundTract = null;
            var links = adjByNodeId[a.item.id] || [];
            for (var li = 0; li < links.length; li++) {
              if (links[li].neighborId === b.item.id) {
                foundTract = links[li];
                break;
              }
            }
            if (foundTract) {
              pulseTract(foundTract.tractIdx, foundTract.forward, col, segStart, segDur, boltEnd);
            } else {
              addBeam(a.pos, b.pos, col, segStart, segDur, boltEnd);
            }
          }
        }
      }

      function fireMemoryBoltImpl(startNodeId, colorHex) {
        var startNd = resolveNodesForId(startNodeId)[0];
        if (!startNd) return;
        var path = [startNd.item.id];
        var visited = {};
        visited[startNd.item.id] = true;
        var curId = startNd.item.id;
        for (var step = 0; step < 4; step++) {
          var links = (adjByNodeId[curId] || []).slice().sort(function (la, lb) {
            var ca = (la.rel === "contradicts" || la.rel === "collides_at_limit" || la.rel === "incompatible_parameterization" || la.rel === "caveat_for") ? 1 : 0;
            var cb = (lb.rel === "contradicts" || lb.rel === "collides_at_limit" || lb.rel === "incompatible_parameterization" || lb.rel === "caveat_for") ? 1 : 0;
            return cb - ca;
          });
          var nextLk = null;
          for (var j = 0; j < links.length; j++) {
            if (!visited[links[j].neighborId]) {
              nextLk = links[j];
              break;
            }
          }
          if (!nextLk) break;
          visited[nextLk.neighborId] = true;
          path.push(nextLk.neighborId);
          curId = nextLk.neighborId;
        }
        firePathBoltImpl(path, colorHex || "#38bdf8");
      }

      return {
        nodes: nodes,
        setData: function (data, opts) { markActive(); rebuildGeometry(data, opts); },
        setSettings: function (s) {
          markActive();
          settings = Object.assign(settings, s || {});
          teamRig.layout(currentScale, settings.showLabels);
        },
        setLayoutMode: function (mode) {
          markActive();
          if (layoutMode === mode) return;
          layoutMode = mode;
          if (mode === "semantic" && camState.dist < currentScale * 4.6) {
            camState.dist = currentScale * 4.8;
            updateCamera();
          } else if (mode === "brain" && camState.dist > currentScale * 4.4) {
            camState.dist = currentScale * 4.2;
            updateCamera();
          }
          if (nodes.length) {
            layoutTransitioning = true;
            rebuildTractsForMode(mode);
          }
          if (retraceCtrl && retraceCtrl.onLayoutChanged) retraceCtrl.onLayoutChanged(mode);
        },
        getLayoutMode: function () { return layoutMode; },
        isSearchFrozen: function () { return searchFocusActive; },

        applyFilter: function (fn) {
          markActive();
          activeFilter = fn;
          var vis = 0;
          var visChanged = false;
          var dummy = new THREE.Object3D();
          for (var i = 0; i < nodes.length; i++) {
            var n = nodes[i];
            var nextVis = !!activeFilter(n.item);
            if (n.visible !== nextVis) visChanged = true;
            n.visible = nextVis;
            if (n.visible) vis++;
            if (instMesh) {
              dummy.position.copy(n.pos);
              dummy.quaternion.copy(n.quat);
              dummy.scale.setScalar(n.visible ? n.radius : 0.0001);
              dummy.updateMatrix();
              instMesh.setMatrixAt(i, dummy.matrix);
              if (haloMesh) haloMesh.setMatrixAt(i, dummy.matrix);
            }
          }
          if (instMesh) instMesh.instanceMatrix.needsUpdate = true;
          if (haloMesh) haloMesh.instanceMatrix.needsUpdate = true;
          if (visChanged && nodes.length) rebuildTractsForMode(layoutMode);
          return vis;
        },

        beginSearchFocus: function () {
          clearBeams();
          searchFocusActive = false;
          litNodeMap = {};
          cortexDimTarget = 1.0;
          boltSeqStart = clock.elapsedTime;
          scheduleAutoReset(clock.elapsedTime + 5.0);
          tractMat.uniforms.uSearchFocus.value = 0.0;
          neuronMat.uniforms.uSearchFocus.value = 0.0;

          if (tractLines) {
            var g = tractLines.geometry;
            var aLit = g.attributes.aLit;
            var aStart = g.attributes.aPulseStart;
            for (var i = 0; i < aLit.count; i++) {
              aLit.setX(i, 0.0);
              aStart.setX(i, -1.0);
            }
            aLit.needsUpdate = true;
            aStart.needsUpdate = true;
          }
          if (instAttrFrozen) {
            for (var j = 0; j < nodes.length; j++) {
              instAttrFrozen.setX(j, 0.0);
            }
            instAttrFrozen.needsUpdate = true;
          }
          if (teamRig.members.researcher) {
            teamRig.members.researcher.activeUntil = clock.elapsedTime + 2.0;
          }
        },

        clearSearchFocus: function () {
          markActive();
          retraceGlowMap = {};
          hasRetraceGlows = false;
          retraceDimOverride = null;
          resetAllFiringVisuals();
        },

        fireFromIntern: function (internKey, nodeIds, colorHex) {
          var nowT = clock.elapsedTime;
          var seqEnd = (boltSeqStart > 0 && nowT - boltSeqStart < 2.0) ? (boltSeqStart + 2.0) : (nowT + 2.0);
          scheduleAutoReset(Math.min(nowT + 5.0, seqEnd + 3.0));
          var m = teamRig.members[internKey] || teamRig.members.researcher;
          if (m) m.activeUntil = seqEnd;

          var validNodes = [];
          var seenValid = {};
          (nodeIds || []).forEach(function (id) {
            resolveNodesForId(id).forEach(function (n) {
              if (!seenValid[n.item.id]) {
                seenValid[n.item.id] = true;
                validNodes.push(n);
              }
            });
          });
          if (!validNodes.length) return;
          var validIds = validNodes.map(function (n) { return n.item.id; });

          var entryNodes = validNodes.slice(0, 3);
          entryNodes.forEach(function (en, idx) {
            if (m && layoutMode === "brain") {
              addBeam(m.worldAnchor, en.pos, colorHex, nowT + idx * 0.05, 0.55, seqEnd);
            }
          });

          var delayArrive = (m && layoutMode === "brain") ? 0.42 : 0.0;
          validIds.forEach(function (id) {
            lightNodeNowOrLater(id, colorHex, delayArrive, null, seqEnd, 2.0);
          });

          var hitSet = {};
          validIds.forEach(function (id) { hitSet[id] = true; });
          var tracedTracts = {};

          entryNodes.forEach(function (en) {
            var eid = en.item.id;
            var links1 = adjByNodeId[eid] || [];
            links1.forEach(function (lk, idx1) {
              if (hitSet[lk.neighborId] || idx1 < 2) {
                if (!tracedTracts[lk.tractIdx]) {
                  tracedTracts[lk.tractIdx] = true;
                  pulseTract(lk.tractIdx, lk.forward, colorHex, nowT + delayArrive + 0.04, 0.65, seqEnd);
                }
                lightNodeNowOrLater(lk.neighborId, colorHex, delayArrive + 0.36, null, seqEnd, 2.0);

                var links2 = adjByNodeId[lk.neighborId] || [];
                links2.slice(0, 2).forEach(function (lk2) {
                  if (hitSet[lk2.neighborId] && !tracedTracts[lk2.tractIdx]) {
                    tracedTracts[lk2.tractIdx] = true;
                    pulseTract(lk2.tractIdx, lk2.forward, colorHex, nowT + delayArrive + 0.52, 0.65, seqEnd);
                  }
                });
              }
            });
          });
        },

        reportToResearcher: function (selectedIds, colorHex, scoresMap) {
          var nowT = clock.elapsedTime;
          var seqEnd = (boltSeqStart > 0 && nowT - boltSeqStart < 2.0) ? (boltSeqStart + 2.0) : (nowT + 2.0);
          scheduleAutoReset(Math.min(nowT + 5.0, seqEnd + 3.0));
          var resMember = teamRig.members.researcher;
          if (resMember) resMember.activeUntil = seqEnd;
          var validNodes = [];
          var seenSel = {};
          (selectedIds || []).forEach(function (id) {
            resolveNodesForId(id).forEach(function (n) {
              if (!seenSel[n.item.id]) {
                seenSel[n.item.id] = true;
                validNodes.push(n);
                lightNodeNowOrLater(n.item.id, "#facc15", 0.0, scoresMap ? { [n.item.id]: scoresMap[id] || scoresMap[n.item.id] } : null, seqEnd, 2.0);
              }
            });
          });
          validNodes.slice(0, 4).forEach(function (n, idx) {
            if (resMember && layoutMode === "brain") {
              addBeam(n.pos, resMember.worldAnchor, colorHex || "#ffffff", nowT + idx * 0.06, 0.65, seqEnd);
            }
          });
        },

        firePathBolt: firePathBoltImpl,
        fireMemoryBolt: fireMemoryBoltImpl,
        setCollisionsOnly: function (enabled) {
          markActive();
          var want = !!enabled;
          if (collisionsOnly === want) return;
          collisionsOnly = want;
          if (nodes.length) rebuildTractsForMode(layoutMode);
        },
        setEnabledEdgeTypes: function (mapObj) {
          markActive();
          enabledEdgeTypes = Object.assign({
            contradicts: true,
            collides_at_limit: true,
            incompatible_parameterization: true,
            caveat_for: true,
            supports: true,
            causal: true,
            associative: true,
          }, mapObj || {});
          if (nodes.length) rebuildTractsForMode(layoutMode);
        },
        setSolidStrings: function (enabled) {
          markActive();
          solidStrings = !!enabled;
          tractMat.uniforms.uSolidMode.value = solidStrings ? 1.0 : 0.0;
          tractMat.blending = solidStrings ? THREE.NormalBlending : THREE.AdditiveBlending;
          tractMat.depthWrite = solidStrings;
          tractMat.needsUpdate = true;
        },
        getEdgeTypeCounts: function () {
          var counts = {
            contradicts: 0,
            collides_at_limit: 0,
            incompatible_parameterization: 0,
            caveat_for: 0,
            supports: 0,
            causal: 0,
            associative: 0,
          };
          (lastEdges || []).forEach(function (e) {
            var cat = classifyEdgeRel(e.rel);
            counts[cat] = (counts[cat] || 0) + 1;
          });
          return counts;
        },
        getEdges: function () { return lastEdges; },
        getCollisionEdgesForNode: function (nodeId) {
          var raw = Math.abs(Number(nodeId)) % 1000000000;
          var rels = { contradicts: 1, collides_at_limit: 1, incompatible_parameterization: 1, caveat_for: 1 };
          var out = [];
          (lastEdges || []).forEach(function (e) {
            if (!rels[e.rel]) return;
            var sRaw = Math.abs(Number(e.src)) % 1000000000;
            var dRaw = Math.abs(Number(e.dst)) % 1000000000;
            if (e.src === nodeId || sRaw === raw) {
              var peer = resolveNodesForId(e.dst)[0] || null;
              out.push({ rel: e.rel, reason: e.reason || "", peerId: e.dst, peerNode: peer });
            } else if (e.dst === nodeId || dRaw === raw) {
              var peer2 = resolveNodesForId(e.src)[0] || null;
              out.push({ rel: e.rel, reason: e.reason || "", peerId: e.src, peerNode: peer2 });
            }
          });
          return out;
        },

        fireNodes: function (ids, colorHex, scoresMap) {
          var nowT = clock.elapsedTime;
          var seqEnd = (boltSeqStart > 0 && nowT - boltSeqStart < 2.0) ? (boltSeqStart + 2.0) : (nowT + 2.0);
          scheduleAutoReset(Math.min(nowT + 5.0, seqEnd + 3.0));
          (ids || []).forEach(function (id) {
            lightNodeNowOrLater(id, colorHex || "#38bdf8", 0.0, scoresMap, seqEnd, 2.0);
          });
        },

        lockInNode: function (id, accepted) {
          var nowT = clock.elapsedTime;
          var boltEnd = nowT + 2.0;
          scheduleAutoReset(nowT + 5.0);
          if (accepted) {
            lightNodeNowOrLater(id, "#facc15", 0.0, null, boltEnd, 2.0);
            lightNodeNowOrLater(id, "#ffffff", 0.25, null, boltEnd, 2.0);
          } else {
            lightNodeNowOrLater(id, "#f43f5e", 0.0, null, boltEnd, 2.0);
          }
        },

        fireCuriosityWave: function (sourceItemId, relatedIds, discoveryId) {
          var nowT = clock.elapsedTime;
          var boltEnd = nowT + 2.0;
          scheduleAutoReset(nowT + 5.0);
          var neoMember = teamRig.members.permanent;
          var pfcMember = teamRig.members.researcher;
          if (neoMember) neoMember.activeUntil = boltEnd;
          if (pfcMember) pfcMember.activeUntil = boltEnd;

          var targets = [];
          var seen = {};
          var srcNode = resolveNodesForId(sourceItemId)[0] || null;
          if (srcNode) {
            targets.push(srcNode.item.id);
            seen[srcNode.item.id] = true;
          }
          (relatedIds || []).forEach(function (rid) {
            if (targets.length >= 4) return;
            var rn = resolveNodesForId(rid)[0];
            if (rn && !seen[rn.item.id]) {
              targets.push(rn.item.id);
              seen[rn.item.id] = true;
            }
          });
          if (!targets.length) {
            for (var i = 0; i < nodes.length && targets.length < 3; i++) {
              if (nodes[i].item && nodes[i].item.brain_region === "neocortex") {
                targets.push(nodes[i].item.id);
              }
            }
          }

          targets.forEach(function (tid, idx) {
            var nd = nodeById[tid];
            if (!nd) return;
            var col = idx % 2 === 0 ? "#38bdf8" : "#a855f7";
            if (neoMember && layoutMode === "brain") {
              addBeam(neoMember.worldAnchor, nd.pos, col, nowT + idx * 0.07, 0.72, boltEnd);
            }
            lightNodeNowOrLater(tid, col, layoutMode === "brain" ? 0.35 + idx * 0.05 : 0.0, null, boltEnd, 2.0);
          });

          if (srcNode && adjByNodeId[srcNode.item.id]) {
            adjByNodeId[srcNode.item.id].slice(0, 3).forEach(function (lk, idx) {
              pulseTract(lk.tractIdx, lk.forward, "#38bdf8", nowT + 0.35 + idx * 0.06, 0.80, boltEnd);
              lightNodeNowOrLater(lk.neighborId, "#a855f7", 0.55, null, boltEnd, 2.0);
            });
          }

          var discNode = resolveNodesForId(discoveryId)[0] || null;
          if (discNode) {
            if (srcNode) {
              addBeam(srcNode.pos, discNode.pos, "#2dd4bf", nowT + 0.35, 0.70, boltEnd);
            }
            if (pfcMember && layoutMode === "brain") {
              addBeam(discNode.pos, pfcMember.worldAnchor, "#facc15", nowT + 0.65, 0.75, boltEnd);
            }
            lightNodeNowOrLater(discNode.item.id, "#38bdf8", 0.25, null, boltEnd, 2.0);
            lightNodeNowOrLater(discNode.item.id, "#facc15", 0.65, null, boltEnd, 2.0);
          }
        },

        fireEdges: function (edgePairs, colorHex) {
          if (!tractLines || !edgePairs || !edgePairs.length) return;
          var nowT = clock.elapsedTime;
          var seqEnd = (boltSeqStart > 0 && nowT - boltSeqStart < 2.0) ? (boltSeqStart + 2.0) : (nowT + 2.0);
          scheduleAutoReset(Math.min(nowT + 5.0, seqEnd + 3.0));
          var dirMap = {};
          edgePairs.forEach(function (p) {
            var aList = resolveNodesForId(p[0]);
            var bList = resolveNodesForId(p[1]);
            aList.forEach(function (na) {
              bList.forEach(function (nb) {
                dirMap[na.item.id + ":" + nb.item.id] = true;
                dirMap[nb.item.id + ":" + na.item.id] = false;
              });
            });
            lightNodeNowOrLater(p[0], colorHex, 0.05, null, seqEnd, 2.0);
            lightNodeNowOrLater(p[1], colorHex, 0.25, null, seqEnd, 2.0);
          });
          tractEntries.forEach(function (tr, idx) {
            var key = tr.src + ":" + tr.dst;
            if (Object.prototype.hasOwnProperty.call(dirMap, key)) {
              pulseTract(idx, dirMap[key], colorHex || "#34d399", nowT, 0.72, seqEnd);
            }
          });
        },

        flyTo: function (node) {
          if (!node) return;
          camState.target.copy(node.pos);
          camState.dist = Math.max(5.5, currentScale * 1.45);
          updateCamera();
          if (callbacks.onZoomChange) callbacks.onZoomChange(getZoomNorm());
        },
        focusRegion: function (regionKey) {
          var r = REGIONS[regionKey];
          if (!r) { camState.target.set(0, -0.12, 0); camState.dist = DEFAULT_CAM.dist; }
          else {
            camState.target.set(r.center[0] * currentScale, r.center[1] * currentScale, r.center[2] * currentScale);
            camState.dist = currentScale * 2.05;
          }
          updateCamera();
          if (callbacks.onZoomChange) callbacks.onZoomChange(getZoomNorm());
        },
        resetView: function () {
          camState = { yaw: DEFAULT_CAM.yaw, pitch: DEFAULT_CAM.pitch, dist: DEFAULT_CAM.dist, target: new THREE.Vector3(0, -0.12, 0) };
          updateCamera();
          if (callbacks.onZoomChange) callbacks.onZoomChange(getZoomNorm());
        },
        getZoomNorm: getZoomNorm,
        setZoomNorm: setZoomNorm,
        resize: function () {
          markActive();
          camera.aspect = window.innerWidth / window.innerHeight;
          camera.updateProjectionMatrix();
          renderer.setSize(window.innerWidth, window.innerHeight);
        },
        getNodeById: function (id) { return resolveNodesForId(id)[0] || null; },
        getNodeByUid: function (uid) { return (uid && nodeByUid[uid]) || null; },
        getAllNodes: function () { return nodes; },
        setRetraceController: function (ctrl) {
          retraceCtrl = ctrl || null;
          if (vrCtrl && vrCtrl.syncRetraceDock) vrCtrl.syncRetraceDock();
        },
        getRetraceContext: function () {
          return {
            renderer: renderer,
            scene: scene,
            camera: camera,
            worldGroup: worldGroup,
            retraceGroup: retraceGroup,
            getScale: function () { return currentScale; },
            getNodeById: function (id) { return resolveNodesForId(id)[0] || null; },
            getAllNodes: function () { return nodes; },
            getTeamAnchor: function (k) {
              var m = teamRig.members[k];
              return m ? m.worldAnchor.clone() : null;
            },
            getLayoutMode: function () { return layoutMode; },
            getCamState: function () { return camState; },
            updateCamera: updateCamera,
            getVrController: function () { return vrCtrl; },
            setRetraceGlows: function (glowObj) {
              retraceGlowMap = glowObj || {};
              hasRetraceGlows = Object.keys(retraceGlowMap).length > 0;
              Object.keys(retraceGlowMap).forEach(function (id) {
                litNodeMap[id] = true;
              });
            },
            clearRetraceGlows: function () {
              retraceGlowMap = {};
              hasRetraceGlows = false;
            },
            setCortexDimOverride: function (valOrNull) {
              retraceDimOverride = valOrNull;
            },
            highlightTeamMember: function (keyOrNull) {
              if (!keyOrNull) return;
              var m = teamRig.members[keyOrNull];
              if (m) m.activeUntil = clock.elapsedTime + 0.55;
            },
            syncOrbitFromCamera: function (lookTarget) {
              var tgt = lookTarget ? lookTarget.clone() : camState.target.clone();
              var off = camera.position.clone().sub(tgt);
              var d = Math.max(currentScale * 0.65, Math.min(currentScale * 10.0, off.length() || camState.dist));
              camState.target.copy(tgt);
              camState.dist = d;
              camState.pitch = Math.max(-1.35, Math.min(1.35, Math.asin(Math.max(-1, Math.min(1, off.y / d)))));
              camState.yaw = Math.atan2(off.x, off.z);
              updateCamera();
            },
          };
        },
        getFiringDebugState: function () {
          return {
            activeBeams: beamGroup.children.length,
            fireCount: Object.keys(fireMap).length,
            litCount: Object.keys(litNodeMap).length,
            autoResetPending: autoResetAt > 0.0,
            searchFocusActive: searchFocusActive,
          };
        },
        start: function () {
          started = true;
          if (!document.hidden && !contextLost) renderer.setAnimationLoop(renderLoop);
        },
      };
    },
  };
})();
