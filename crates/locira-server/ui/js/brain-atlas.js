/* Sculpted 3D Anatomical Living Brain Atlas (WebGL2 + WebXR, InstancedMesh, Fresnel Sulci Shader). */
(function () {
  "use strict";
  var FG = (window.FG = window.FG || {});

  var BRAIN_SCALE = 6.2;

  var REGIONS = {
    pfc:           { label: "Prefrontal Cortex", center: [0.0, 0.14, 0.82],   radii: [0.46, 0.34, 0.30], color: "#38bdf8" },
    hippocampus:   { label: "Hippocampus",       center: [0.0, -0.18, 0.04],  radii: [0.22, 0.14, 0.28], color: "#a855f7" },
    neocortex:     { label: "Neocortex",         center: [0.0, 0.42, -0.04],  radii: [0.78, 0.42, 0.86], color: "#60a5fa" },
    basal_ganglia: { label: "Basal Ganglia",     center: [0.0, -0.58, -0.72], radii: [0.42, 0.22, 0.28], color: "#facc15" },
    occipital:     { label: "Occipital Lobe",    center: [0.0, 0.02, -0.92],  radii: [0.42, 0.28, 0.24], color: "#2dd4bf" },
    temporal:      { label: "Temporal Lobe",     center: [0.0, -0.26, 0.16],  radii: [0.76, 0.22, 0.44], color: "#fb923c" },
    amygdala:      { label: "Amygdala",          center: [0.0, -0.24, 0.28],  radii: [0.16, 0.11, 0.12], color: "#f43f5e" },
  };
  FG.REGIONS = REGIONS;

  function hash01(seed) {
    var x = Math.sin(seed * 12.9898 + 78.233) * 43758.5453;
    return x - Math.floor(x);
  }

  function brainPosForItem(it, idx) {
    var reg = REGIONS[it.brain_region] || REGIONS.hippocampus;
    var u = hash01(it.id * 3 + 1) * Math.PI * 2;
    var v = Math.acos(2 * hash01(it.id * 5 + 2) - 1);
    var rScale = 0.30 + 0.65 * Math.cbrt(hash01(it.id * 7 + 3));
    if (it.brain_region === "neocortex") rScale = 0.78 + 0.16 * hash01(it.id * 11);

    var side = idx % 2 === 0 ? 1 : -1;
    var x = reg.center[0] + Math.sin(v) * Math.cos(u) * reg.radii[0] * rScale;
    if (it.brain_region === "temporal" || it.brain_region === "hippocampus" || it.brain_region === "amygdala") {
      x = side * (Math.abs(x) * 0.45 + reg.radii[0] * 0.48);
    } else if (it.brain_region === "neocortex" || it.brain_region === "pfc" || it.brain_region === "occipital") {
      // Keep out of the central longitudinal fissure
      if (Math.abs(x) < 0.08) x = side * (0.09 + Math.abs(x));
    }
    var y = reg.center[1] + Math.cos(v) * reg.radii[1] * rScale;
    var z = reg.center[2] + Math.sin(v) * Math.sin(u) * reg.radii[2] * rScale;
    return new THREE.Vector3(x * BRAIN_SCALE, y * BRAIN_SCALE, z * BRAIN_SCALE);
  }

  function semanticPosForItem(it) {
    var h1 = hash01(it.id * 13 + 7) * 2 - 1;
    var h2 = hash01(it.id * 17 + 19) * 2 - 1;
    var h3 = hash01(it.id * 23 + 31) * 2 - 1;
    return new THREE.Vector3(h1 * 9.5, h2 * 6.8, h3 * 9.5);
  }

  /* Smooth 3D ridged gyri/sulci noise (0 = deep sulcus, 1 = raised gyrus ridge) */
  function gyriField(x, y, z) {
    var f1 = Math.sin(x * 7.2 + Math.cos(z * 5.4) * 1.6) * Math.cos(y * 6.8 + Math.sin(x * 4.9) * 1.4);
    var f2 = Math.sin(z * 9.6 - y * 6.2 + Math.sin(x * 8.1)) * 0.55;
    var f3 = Math.cos((x + y - z) * 11.4 + Math.sin(z * 7.7) * 1.3) * 0.30;
    var ridge = 1.0 - Math.abs(f1 * 0.55 + f2 * 0.30 + f3 * 0.15);
    return Math.max(0.0, Math.min(1.0, Math.pow(ridge, 1.55)));
  }

  function createCortexMaterial(baseColorHex, rimColorHex, opacityBase) {
    return new THREE.ShaderMaterial({
      uniforms: {
        uBaseColor: { value: new THREE.Color(baseColorHex) },
        uRimColor: { value: new THREE.Color(rimColorHex) },
        uOpacity: { value: opacityBase },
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
        "uniform float uOpacity;",
        "varying vec3 vNormalView;",
        "varying vec3 vViewDir;",
        "varying float vSulcus;",
        "void main() {",
        "  vec3 N = normalize(vNormalView);",
        "  vec3 V = normalize(vViewDir);",
        "  float ndotv = abs(dot(N, V));",
        "  float fresnel = pow(1.0 - ndotv, 2.35);",
        "  float sulcusAO = mix(0.28, 1.15, vSulcus);",
        "  vec3 sulcusCrease = uBaseColor * 0.32;",
        "  vec3 gyriSurf = mix(sulcusCrease, uBaseColor, vSulcus);",
        "  vec3 col = mix(gyriSurf * sulcusAO, uRimColor, clamp(fresnel * 1.25, 0.0, 1.0));",
        "  float alpha = clamp(uOpacity * (0.55 + 0.45 * vSulcus) + fresnel * 0.52, 0.06, 0.62);",
        "  gl_FragColor = vec4(col, alpha);",
        "}",
      ].join("\n"),
      transparent: true,
      depthWrite: false,
      side: THREE.FrontSide,
    });
  }

  function sculptHemisphereGeometry(side) {
    var geo = new THREE.SphereGeometry(1.0, 64, 48);
    var pos = geo.attributes.position;
    var sulcusAttr = new Float32Array(pos.count);

    for (var i = 0; i < pos.count; i++) {
      var ux = pos.getX(i);
      var uy = pos.getY(i);
      var uz = pos.getZ(i);

      // 1. Real encephalon silhouette proportions
      var x = ux * 0.50;
      var y = uy * 0.80;
      var z = uz * 1.18;

      // Taper frontal pole (+Z) & occipital pole (-Z), lift parietal dome
      var frontFactor = Math.max(0.0, uz);
      var backFactor = Math.max(0.0, -uz);
      x *= 1.0 - 0.16 * frontFactor * frontFactor - 0.22 * backFactor * backFactor;
      y *= 1.0 - 0.14 * frontFactor * frontFactor - 0.16 * backFactor * backFactor;
      y += 0.10 * Math.exp(-uz * uz * 2.2) * (1.0 - Math.max(0.0, -uy));

      // Flatten base of frontal & occipital lobes slightly
      if (y < -0.25) {
        y = -0.25 + (y + 0.25) * 0.42;
      }

      // 2. Bulge Temporal Lobe laterally & inferiorly on lateral lower side (z in [-0.25, 0.55])
      var tempMask = Math.exp(-Math.pow((uz - 0.14) / 0.46, 2.0)) * Math.exp(-Math.pow((uy + 0.36) / 0.34, 2.0));
      var lateralMask = Math.max(0.0, side * ux);
      x += side * tempMask * lateralMask * 0.20;
      y -= tempMask * 0.22;
      z += tempMask * 0.08;

      // 3. Carve Sylvian (Lateral) Fissure above temporal lobe
      var sylvianLine = -0.14 + 0.30 * (uz - 0.15);
      var distSyl = Math.abs(uy - sylvianLine);
      if (uz > -0.35 && uz < 0.65 && lateralMask > 0.25) {
        var sylGroove = Math.exp(-Math.pow(distSyl / 0.09, 2.0)) * lateralMask;
        x -= side * sylGroove * 0.09;
      }

      // 4. Carve Longitudinal Fissure down the midline
      if (side * x < 0.02) {
        x = side * (0.04 + (side * x + 1.0) * 0.015);
      }
      // Shift hemisphere slightly away from midline
      x += side * 0.38;

      // 5. Multi-octave Gyri & Sulci folds
      var ridge = gyriField(x * 1.15, y * 1.15, z * 1.15);
      // Soften folds on flat medial wall
      var medialFade = Math.min(1.0, Math.abs(x - side * 0.04) * 3.0);
      var disp = (ridge - 0.45) * 0.072 * medialFade;
      var len = Math.sqrt(ux * ux + uy * uy + uz * uz) || 1.0;
      x += (ux / len) * disp;
      y += (uy / len) * disp;
      z += (uz / len) * disp;

      pos.setXYZ(i, x * BRAIN_SCALE, y * BRAIN_SCALE, z * BRAIN_SCALE);
      sulcusAttr[i] = ridge;
    }

    geo.setAttribute("aSulcus", new THREE.BufferAttribute(sulcusAttr, 1));
    geo.computeVertexNormals();
    return geo;
  }

  function sculptCerebellumLobe(side) {
    var geo = new THREE.SphereGeometry(1.0, 42, 32);
    var pos = geo.attributes.position;
    var sulcusAttr = new Float32Array(pos.count);

    for (var i = 0; i < pos.count; i++) {
      var ux = pos.getX(i);
      var uy = pos.getY(i);
      var uz = pos.getZ(i);

      var x = ux * 0.38 + side * 0.32;
      var y = uy * 0.27 - 0.56;
      var z = uz * 0.32 - 0.72;

      // Horizontal cerebellar folia striations
      var folia = 0.5 + 0.5 * Math.sin(uy * 26.0 + ux * 2.5);
      var disp = (folia - 0.5) * 0.028;
      x += ux * disp;
      y += uy * disp;
      z += uz * disp;

      pos.setXYZ(i, x * BRAIN_SCALE, y * BRAIN_SCALE, z * BRAIN_SCALE);
      sulcusAttr[i] = folia;
    }
    geo.setAttribute("aSulcus", new THREE.BufferAttribute(sulcusAttr, 1));
    geo.computeVertexNormals();
    return geo;
  }

  function buildBrainstemGeometry() {
    var curve = new THREE.CatmullRomCurve3([
      new THREE.Vector3(0, -0.18 * BRAIN_SCALE, -0.16 * BRAIN_SCALE),
      new THREE.Vector3(0, -0.44 * BRAIN_SCALE, -0.20 * BRAIN_SCALE),
      new THREE.Vector3(0, -0.76 * BRAIN_SCALE, -0.32 * BRAIN_SCALE),
      new THREE.Vector3(0, -1.16 * BRAIN_SCALE, -0.42 * BRAIN_SCALE),
    ]);
    var geo = new THREE.TubeGeometry(curve, 24, 0.16 * BRAIN_SCALE, 20, false);
    var pos = geo.attributes.position;
    var sulcusAttr = new Float32Array(pos.count);
    for (var i = 0; i < pos.count; i++) {
      var x = pos.getX(i);
      var y = pos.getY(i);
      var z = pos.getZ(i);
      var yn = y / BRAIN_SCALE;
      // Anterior Pons bulge around y = -0.48, taper downward into medulla
      var pons = Math.exp(-Math.pow((yn + 0.48) / 0.16, 2.0));
      var taper = yn < -0.5 ? Math.max(0.55, 1.0 + (yn + 0.5) * 0.65) : 1.0;
      x *= taper * (1.0 + pons * 0.32);
      if (z > -0.22 * BRAIN_SCALE) z += pons * 0.08 * BRAIN_SCALE;
      pos.setXYZ(i, x, y, z);
      sulcusAttr[i] = 0.65;
    }
    geo.setAttribute("aSulcus", new THREE.BufferAttribute(sulcusAttr, 1));
    geo.computeVertexNormals();
    return geo;
  }

  function buildAnatomicalBrain(scene) {
    var group = new THREE.Group();
    var cortexMat = createCortexMaterial("#1d4ed8", "#38bdf8", 0.14);
    var cortexWireMat = new THREE.MeshBasicMaterial({
      color: 0x38bdf8,
      wireframe: true,
      transparent: true,
      opacity: 0.045,
    });

    [-1, 1].forEach(function (side) {
      var hemiGeo = sculptHemisphereGeometry(side);
      group.add(new THREE.Mesh(hemiGeo, cortexMat));
      group.add(new THREE.Mesh(hemiGeo, cortexWireMat));
    });

    var cerebMat = createCortexMaterial("#0f766e", "#facc15", 0.18);
    [-1, 1].forEach(function (side) {
      var cGeo = sculptCerebellumLobe(side);
      group.add(new THREE.Mesh(cGeo, cerebMat));
    });

    var stemMat = createCortexMaterial("#1e3a8a", "#60a5fa", 0.22);
    group.add(new THREE.Mesh(buildBrainstemGeometry(), stemMat));

    // Inner Corpus Callosum arch
    var ccCurve = new THREE.CatmullRomCurve3([
      new THREE.Vector3(0, 0.06 * BRAIN_SCALE, 0.36 * BRAIN_SCALE),
      new THREE.Vector3(0, 0.20 * BRAIN_SCALE, 0.04 * BRAIN_SCALE),
      new THREE.Vector3(0, 0.08 * BRAIN_SCALE, -0.34 * BRAIN_SCALE),
    ]);
    var ccGeo = new THREE.TubeGeometry(ccCurve, 20, 0.09 * BRAIN_SCALE, 10, false);
    ccGeo.scale(1.8, 0.55, 1.0);
    group.add(new THREE.Mesh(ccGeo, new THREE.MeshBasicMaterial({
      color: 0x93c5fd,
      transparent: true,
      opacity: 0.12,
      depthWrite: false,
    })));

    // Paired Hippocampal arches (violet) & Amygdala almonds (crimson)
    [-1, 1].forEach(function (side) {
      var hipCurve = new THREE.CatmullRomCurve3([
        new THREE.Vector3(side * 0.20 * BRAIN_SCALE, -0.18 * BRAIN_SCALE, 0.20 * BRAIN_SCALE),
        new THREE.Vector3(side * 0.24 * BRAIN_SCALE, -0.14 * BRAIN_SCALE, -0.04 * BRAIN_SCALE),
        new THREE.Vector3(side * 0.18 * BRAIN_SCALE, -0.02 * BRAIN_SCALE, -0.24 * BRAIN_SCALE),
      ]);
      var hipMesh = new THREE.Mesh(
        new THREE.TubeGeometry(hipCurve, 16, 0.045 * BRAIN_SCALE, 8, false),
        new THREE.MeshBasicMaterial({ color: 0xa855f7, transparent: true, opacity: 0.24, depthWrite: false })
      );
      group.add(hipMesh);

      var amyg = new THREE.Mesh(
        new THREE.SphereGeometry(0.065 * BRAIN_SCALE, 12, 10),
        new THREE.MeshBasicMaterial({ color: 0xf43f5e, transparent: true, opacity: 0.28, depthWrite: false })
      );
      amyg.position.set(side * 0.20 * BRAIN_SCALE, -0.22 * BRAIN_SCALE, 0.28 * BRAIN_SCALE);
      group.add(amyg);
    });

    // Subtle anatomical region landmark beacons (always visible even on an empty brain)
    Object.keys(REGIONS).forEach(function (rk) {
      var reg = REGIONS[rk];
      var beacon = new THREE.Mesh(
        new THREE.SphereGeometry(0.18, 10, 8),
        new THREE.MeshBasicMaterial({ color: reg.color, transparent: true, opacity: 0.35 })
      );
      beacon.position.set(reg.center[0] * BRAIN_SCALE, reg.center[1] * BRAIN_SCALE, reg.center[2] * BRAIN_SCALE);
      group.add(beacon);
    });

    scene.add(group);
    return group;
  }

  FG.scene = {
    BrainAtlas: function (canvas, callbacks) {
      var renderer = new THREE.WebGLRenderer({ canvas: canvas, antialias: true, powerPreference: "high-performance" });
      renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
      renderer.setSize(window.innerWidth, window.innerHeight);

      var scene = new THREE.Scene();
      scene.background = new THREE.Color(0x030611);
      scene.fog = new THREE.FogExp2(0x030611, 0.015);

      var camera = new THREE.PerspectiveCamera(48, window.innerWidth / window.innerHeight, 0.1, 200);
      // Classic 3/4 lateral-anterior brain view showing frontal, temporal, occipital, cerebellum & brainstem
      var DEFAULT_CAM = { yaw: 1.05, pitch: 0.16, dist: 23.5 };
      var camState = { yaw: DEFAULT_CAM.yaw, pitch: DEFAULT_CAM.pitch, dist: DEFAULT_CAM.dist, target: new THREE.Vector3(0, -0.6, 0) };

      function updateCamera() {
        camera.position.set(
          camState.target.x + camState.dist * Math.cos(camState.pitch) * Math.sin(camState.yaw),
          camState.target.y + camState.dist * Math.sin(camState.pitch),
          camState.target.z + camState.dist * Math.cos(camState.pitch) * Math.cos(camState.yaw)
        );
        camera.lookAt(camState.target);
      }
      updateCamera();

      var cortexShell = buildAnatomicalBrain(scene);
      var neuronGroup = new THREE.Group();
      scene.add(neuronGroup);

      var settings = { autoRotate: true, rotateSpeed: 0.08, showLabels: true, showEdges: true, showCortex: true };
      var layoutMode = "brain";
      var nodes = [];
      var nodeById = {};
      var instMesh = null;
      var haloMesh = null;
      var tractLines = null;
      var tractMat = FG.synapse.createTractMaterial();
      var tractEntries = [];
      var activeFilter = function () { return true; };
      var fireMap = {};
      var clock = new THREE.Clock();
      var vrCtrl = FG.vr ? FG.vr.attach(renderer, scene, camera, pickFromRay) : null;

      var drag = null;
      var moved = false;
      var raycaster = new THREE.Raycaster();
      var mouse = new THREE.Vector2();

      canvas.addEventListener("pointerdown", function (e) {
        drag = { x: e.clientX, y: e.clientY };
        moved = false;
      });
      window.addEventListener("pointermove", function (e) {
        if (drag) {
          var dx = e.clientX - drag.x;
          var dy = e.clientY - drag.y;
          if (Math.abs(dx) + Math.abs(dy) > 3) moved = true;
          drag.x = e.clientX; drag.y = e.clientY;
          camState.yaw -= dx * 0.006;
          camState.pitch = Math.max(-1.35, Math.min(1.35, camState.pitch + dy * 0.006));
          updateCamera();
        } else if (callbacks.onHover && instMesh) {
          mouse.x = (e.clientX / window.innerWidth) * 2 - 1;
          mouse.y = -(e.clientY / window.innerHeight) * 2 + 1;
          raycaster.setFromCamera(mouse, camera);
          var hits = raycaster.intersectObject(instMesh);
          if (hits.length && nodes[hits[0].instanceId] && nodes[hits[0].instanceId].visible) {
            callbacks.onHover(nodes[hits[0].instanceId], e.clientX, e.clientY);
          } else {
            callbacks.onHover(null, e.clientX, e.clientY);
          }
        }
      });
      window.addEventListener("pointerup", function (e) {
        if (drag && !moved && instMesh) {
          mouse.x = (e.clientX / window.innerWidth) * 2 - 1;
          mouse.y = -(e.clientY / window.innerHeight) * 2 + 1;
          raycaster.setFromCamera(mouse, camera);
          pickFromRay(raycaster);
        }
        drag = null;
      });
      canvas.addEventListener("wheel", function (e) {
        e.preventDefault();
        camState.dist = Math.max(5.5, Math.min(60, camState.dist * (1 + e.deltaY * 0.001)));
        updateCamera();
      }, { passive: false });

      function pickFromRay(rc) {
        if (!instMesh) return;
        var hits = rc.intersectObject(instMesh);
        if (hits.length) {
          var n = nodes[hits[0].instanceId];
          if (n && n.visible && callbacks.onSelect) {
            callbacks.onSelect(n);
            if (vrCtrl) vrCtrl.showPopup(n.item.title, n.item.snippet || n.item.text || "");
          }
        }
      }

      function rebuildGeometry(data) {
        if (instMesh) { neuronGroup.remove(instMesh); instMesh.geometry.dispose(); instMesh.material.dispose(); instMesh = null; }
        if (haloMesh) { neuronGroup.remove(haloMesh); haloMesh.geometry.dispose(); haloMesh.material.dispose(); haloMesh = null; }
        if (tractLines) { neuronGroup.remove(tractLines); tractLines.geometry.dispose(); tractLines = null; }

        var items = data.items || [];
        nodes = [];
        nodeById = {};
        var count = Math.min(items.length, 20000);
        if (count === 0) return;

        var geo = new THREE.SphereGeometry(0.22, 12, 10);
        var mat = new THREE.MeshBasicMaterial({ color: 0xffffff });
        instMesh = new THREE.InstancedMesh(geo, mat, count);
        instMesh.instanceMatrix.setUsage(THREE.DynamicDrawUsage);

        var hGeo = new THREE.SphereGeometry(0.46, 10, 8);
        var hMat = new THREE.MeshBasicMaterial({
          color: 0xffffff,
          transparent: true,
          opacity: 0.22,
          blending: THREE.AdditiveBlending,
          depthWrite: false,
        });
        haloMesh = new THREE.InstancedMesh(hGeo, hMat, count);
        haloMesh.instanceMatrix.setUsage(THREE.DynamicDrawUsage);

        var dummy = new THREE.Object3D();
        var col = new THREE.Color();

        for (var i = 0; i < count; i++) {
          var it = items[i];
          var bp = brainPosForItem(it, i);
          var sp = semanticPosForItem(it);
          var reg = REGIONS[it.brain_region] || REGIONS.hippocampus;
          var baseCol = new THREE.Color(reg.color);
          var radius = it.pinned ? 1.38 : (it.lesson_stage === "graduated" ? 1.30 : 0.92);
          if (it.ephemeral) radius = 1.22;

          var node = {
            idx: i,
            item: it,
            brainPos: bp,
            semPos: sp,
            pos: bp.clone(),
            baseColor: baseCol,
            radius: radius,
            visible: true,
            scoreBreakdown: null,
          };
          nodes.push(node);
          nodeById[it.id] = node;

          dummy.position.copy(node.pos);
          dummy.scale.setScalar(radius);
          dummy.updateMatrix();
          instMesh.setMatrixAt(i, dummy.matrix);
          haloMesh.setMatrixAt(i, dummy.matrix);
          col.copy(baseCol);
          instMesh.setColorAt(i, col);
          haloMesh.setColorAt(i, col);
        }
        instMesh.instanceMatrix.needsUpdate = true;
        haloMesh.instanceMatrix.needsUpdate = true;
        if (instMesh.instanceColor) instMesh.instanceColor.needsUpdate = true;
        if (haloMesh.instanceColor) haloMesh.instanceColor.needsUpdate = true;
        neuronGroup.add(instMesh);
        neuronGroup.add(haloMesh);

        // Merged White-Matter Bezier Tracts (1 draw call)
        var edges = data.edges || [];
        var positions = [];
        var progresses = [];
        var pulseStarts = [];
        var baseColors = [];
        var pulseColors = [];
        tractEntries = [];

        edges.forEach(function (e) {
          var a = nodeById[e.src];
          var b = nodeById[e.dst];
          if (!a || !b) return;
          var mid = a.pos.clone().add(b.pos).multiplyScalar(0.5);
          // Arch gently through interior white-matter corpus callosum
          mid.y += 1.1;
          mid.multiplyScalar(0.84);
          var curve = new THREE.QuadraticBezierCurve3(a.pos, mid, b.pos);
          var pts = curve.getPoints(16);
          var startVert = positions.length / 3;
          var cA = a.baseColor;
          for (var s = 0; s < pts.length - 1; s++) {
            var p0 = pts[s], p1 = pts[s + 1];
            positions.push(p0.x, p0.y, p0.z, p1.x, p1.y, p1.z);
            progresses.push(s / (pts.length - 1), (s + 1) / (pts.length - 1));
            pulseStarts.push(-1, -1);
            baseColors.push(cA.r, cA.g, cA.b, cA.r, cA.g, cA.b);
            pulseColors.push(0.22, 0.74, 0.97, 0.22, 0.74, 0.97);
          }
          tractEntries.push({ src: e.src, dst: e.dst, startVert: startVert, vertCount: (pts.length - 1) * 2 });
        });

        if (positions.length > 0) {
          var tGeo = new THREE.BufferGeometry();
          tGeo.setAttribute("position", new THREE.Float32BufferAttribute(positions, 3));
          tGeo.setAttribute("aProgress", new THREE.Float32BufferAttribute(progresses, 1));
          tGeo.setAttribute("aPulseStart", new THREE.Float32BufferAttribute(pulseStarts, 1));
          tGeo.setAttribute("aBaseColor", new THREE.Float32BufferAttribute(baseColors, 3));
          tGeo.setAttribute("aPulseColor", new THREE.Float32BufferAttribute(pulseColors, 3));
          tractLines = new THREE.LineSegments(tGeo, tractMat);
          tractLines.visible = settings.showEdges;
          neuronGroup.add(tractLines);
        }
      }

      var dummyTick = new THREE.Object3D();
      var tmpColor = new THREE.Color();
      var whiteColor = new THREE.Color(0xffffff);

      function renderLoop() {
        var dt = clock.getDelta();
        var elapsed = clock.elapsedTime;
        tractMat.uniforms.uTime.value = elapsed;

        if (settings.autoRotate && !drag) {
          camState.yaw += settings.rotateSpeed * dt;
          updateCamera();
        }
        cortexShell.visible = settings.showCortex && layoutMode === "brain";
        if (tractLines) tractLines.visible = settings.showEdges;

        if (instMesh) {
          var dirtyMatrix = false;
          var dirtyColor = false;
          for (var i = 0; i < nodes.length; i++) {
            var n = nodes[i];
            var targetPos = layoutMode === "brain" ? n.brainPos : n.semPos;
            if (n.pos.distanceToSquared(targetPos) > 0.0005) {
              n.pos.lerp(targetPos, 0.14);
              dirtyMatrix = true;
            }
            var fire = fireMap[n.item.id];
            var boost = 0.0;
            if (fire) {
              var age = elapsed - fire.t;
              if (age < 2.4) {
                boost = Math.max(0, 1.0 - age / 2.4);
                dirtyMatrix = true;
                dirtyColor = true;
              } else {
                delete fireMap[n.item.id];
                dirtyMatrix = true;
                dirtyColor = true;
              }
            }
            if (dirtyMatrix) {
              var sc = n.visible ? n.radius * (1.0 + boost * 1.25) : 0.0001;
              dummyTick.position.copy(n.pos);
              dummyTick.scale.setScalar(sc);
              dummyTick.updateMatrix();
              instMesh.setMatrixAt(i, dummyTick.matrix);
              if (haloMesh) {
                dummyTick.scale.setScalar(n.visible ? sc * (1.0 + boost * 0.65) : 0.0001);
                dummyTick.updateMatrix();
                haloMesh.setMatrixAt(i, dummyTick.matrix);
              }
            }
            if (dirtyColor) {
              tmpColor.copy(n.baseColor).lerp(fire ? fire.color : whiteColor, boost * 0.85);
              instMesh.setColorAt(i, tmpColor);
              if (haloMesh) haloMesh.setColorAt(i, tmpColor);
            }
          }
          if (dirtyMatrix) {
            instMesh.instanceMatrix.needsUpdate = true;
            if (haloMesh) haloMesh.instanceMatrix.needsUpdate = true;
          }
          if (dirtyColor) {
            if (instMesh.instanceColor) instMesh.instanceColor.needsUpdate = true;
            if (haloMesh && haloMesh.instanceColor) haloMesh.instanceColor.needsUpdate = true;
          }
        }

        if (vrCtrl) vrCtrl.update();
        renderer.render(scene, camera);
      }

      return {
        nodes: nodes,
        setData: function (data) { rebuildGeometry(data); },
        setSettings: function (s) { settings = Object.assign(settings, s || {}); },
        setLayoutMode: function (mode) { layoutMode = mode; },
        getLayoutMode: function () { return layoutMode; },
        applyFilter: function (fn) {
          activeFilter = fn;
          var vis = 0;
          var dummy = new THREE.Object3D();
          for (var i = 0; i < nodes.length; i++) {
            var n = nodes[i];
            n.visible = !!activeFilter(n.item);
            if (n.visible) vis++;
            if (instMesh) {
              dummy.position.copy(n.pos);
              dummy.scale.setScalar(n.visible ? n.radius : 0.0001);
              dummy.updateMatrix();
              instMesh.setMatrixAt(i, dummy.matrix);
              if (haloMesh) haloMesh.setMatrixAt(i, dummy.matrix);
            }
          }
          if (instMesh) instMesh.instanceMatrix.needsUpdate = true;
          if (haloMesh) haloMesh.instanceMatrix.needsUpdate = true;
          return vis;
        },
        fireNodes: function (ids, colorHex, scoresMap) {
          var nowT = clock.elapsedTime;
          var c = new THREE.Color(colorHex || "#38bdf8");
          (ids || []).forEach(function (id) {
            fireMap[id] = { t: nowT, color: c };
            if (scoresMap && scoresMap[id] && nodeById[id]) {
              nodeById[id].scoreBreakdown = scoresMap[id];
            }
          });
        },
        fireEdges: function (edgePairs, colorHex) {
          if (!tractLines || !edgePairs || !edgePairs.length) return;
          var nowT = clock.elapsedTime;
          var attrStart = tractLines.geometry.attributes.aPulseStart;
          var attrCol = tractLines.geometry.attributes.aPulseColor;
          var c = new THREE.Color(colorHex || "#38bdf8");
          var setMap = {};
          edgePairs.forEach(function (p) { setMap[p[0] + ":" + p[1]] = true; setMap[p[1] + ":" + p[0]] = true; });
          tractEntries.forEach(function (tr) {
            if (setMap[tr.src + ":" + tr.dst]) {
              for (var v = tr.startVert; v < tr.startVert + tr.vertCount; v++) {
                attrStart.setX(v, nowT);
                attrCol.setXYZ(v, c.r, c.g, c.b);
              }
            }
          });
          attrStart.needsUpdate = true;
          attrCol.needsUpdate = true;
        },
        flyTo: function (node) {
          if (!node) return;
          camState.target.copy(node.pos);
          camState.dist = 9.5;
          updateCamera();
        },
        focusRegion: function (regionKey) {
          var r = REGIONS[regionKey];
          if (!r) { camState.target.set(0, -0.6, 0); camState.dist = DEFAULT_CAM.dist; }
          else { camState.target.set(r.center[0] * BRAIN_SCALE, r.center[1] * BRAIN_SCALE, r.center[2] * BRAIN_SCALE); camState.dist = 12.5; }
          updateCamera();
        },
        resetView: function () {
          camState = { yaw: DEFAULT_CAM.yaw, pitch: DEFAULT_CAM.pitch, dist: DEFAULT_CAM.dist, target: new THREE.Vector3(0, -0.6, 0) };
          updateCamera();
        },
        resize: function () {
          camera.aspect = window.innerWidth / window.innerHeight;
          camera.updateProjectionMatrix();
          renderer.setSize(window.innerWidth, window.innerHeight);
        },
        getNodeById: function (id) { return nodeById[id] || null; },
        getAllNodes: function () { return nodes; },
        start: function () { renderer.setAnimationLoop(renderLoop); },
      };
    },
  };
})();
