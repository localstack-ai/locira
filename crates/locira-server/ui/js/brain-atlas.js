/* 3D Anatomical Brain Atlas (InstancedMesh + White-Matter GLSL + Semantic Space Toggle + VR). */
(function () {
  "use strict";
  var FG = (window.FG = window.FG || {});

  var REGIONS = {
    pfc:           { label: "Prefrontal Cortex", center: [0.0, 0.18, 0.62],  radii: [0.38, 0.25, 0.24], color: "#38bdf8" },
    hippocampus:   { label: "Hippocampus",       center: [0.0, -0.10, 0.02], radii: [0.24, 0.12, 0.22], color: "#a855f7" },
    neocortex:     { label: "Neocortex",         center: [0.0, 0.34, -0.05], radii: [0.76, 0.44, 0.68], color: "#60a5fa" },
    basal_ganglia: { label: "Basal Ganglia",     center: [0.0, -0.34, -0.26],radii: [0.32, 0.18, 0.20], color: "#facc15" },
    occipital:     { label: "Occipital Lobe",    center: [0.0, 0.04, -0.68], radii: [0.34, 0.22, 0.20], color: "#2dd4bf" },
    temporal:      { label: "Temporal Lobe",     center: [0.0, -0.14, 0.05], radii: [0.68, 0.18, 0.34], color: "#fb923c" },
    amygdala:      { label: "Amygdala",          center: [0.0, -0.18, 0.24], radii: [0.20, 0.09, 0.10], color: "#f43f5e" },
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
    var rScale = 0.35 + 0.65 * Math.cbrt(hash01(it.id * 7 + 3));
    if (it.brain_region === "neocortex") rScale = 0.80 + 0.18 * hash01(it.id * 11);

    var side = (idx % 2 === 0 ? 1 : -1);
    var x = reg.center[0] + Math.sin(v) * Math.cos(u) * reg.radii[0] * rScale;
    if (it.brain_region === "temporal" || it.brain_region === "hippocampus" || it.brain_region === "amygdala") {
      x = side * (Math.abs(x) * 0.55 + reg.radii[0] * 0.35);
    }
    var y = reg.center[1] + Math.cos(v) * reg.radii[1] * rScale;
    var z = reg.center[2] + Math.sin(v) * Math.sin(u) * reg.radii[2] * rScale;
    var SCALE = 12.0;
    return new THREE.Vector3(x * SCALE, y * SCALE, z * SCALE);
  }

  function semanticPosForItem(it) {
    var h1 = hash01(it.id * 13 + 7) * 2 - 1;
    var h2 = hash01(it.id * 17 + 19) * 2 - 1;
    var h3 = hash01(it.id * 23 + 31) * 2 - 1;
    return new THREE.Vector3(h1 * 10.5, h2 * 7.5, h3 * 10.5);
  }

  function buildCortexShell(scene) {
    var group = new THREE.Group();
    // Dual cerebral hemisphere wireframes + cerebellum silhouette
    [-1, 1].forEach(function (side) {
      var geo = new THREE.IcosahedronGeometry(6.8, 3);
      var pos = geo.attributes.position;
      for (var i = 0; i < pos.count; i++) {
        var x = pos.getX(i);
        var y = pos.getY(i);
        var z = pos.getZ(i);
        // Sculpt hemisphere profile: flatten medial wall, elongate A-P axis, fold gyri subtly
        if (side < 0 && x > 0.2) x *= 0.12;
        if (side > 0 && x < -0.2) x *= 0.12;
        var gyri = 1.0 + 0.045 * Math.sin(x * 1.9 + y * 2.1) * Math.cos(z * 1.7);
        pos.setXYZ(i, (x * 0.78 + side * 2.75) * gyri, (y * 0.84 + 0.9) * gyri, (z * 1.28) * gyri);
      }
      geo.computeVertexNormals();
      var wire = new THREE.Mesh(
        geo,
        new THREE.MeshBasicMaterial({ color: 0x38bdf8, wireframe: true, transparent: true, opacity: 0.065 })
      );
      group.add(wire);
    });

    // Cerebellum silhouette at lower rear
    var cGeo = new THREE.SphereGeometry(3.4, 18, 12);
    cGeo.scale(1.25, 0.72, 0.82);
    var cMesh = new THREE.Mesh(
      cGeo,
      new THREE.MeshBasicMaterial({ color: 0xfacc15, wireframe: true, transparent: true, opacity: 0.08 })
    );
    cMesh.position.set(0, -4.1, -4.4);
    group.add(cMesh);

    scene.add(group);
    return group;
  }

  FG.scene = {
    BrainAtlas: function (canvas, callbacks) {
      var renderer = new THREE.WebGLRenderer({ canvas: canvas, antialias: true, powerPreference: "high-performance" });
      renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
      renderer.setSize(window.innerWidth, window.innerHeight);

      var scene = new THREE.Scene();
      scene.background = new THREE.Color(0x040711);
      scene.fog = new THREE.FogExp2(0x040711, 0.016);

      var camera = new THREE.PerspectiveCamera(52, window.innerWidth / window.innerHeight, 0.1, 200);
      var camState = { yaw: 0.45, pitch: 0.25, dist: 28, target: new THREE.Vector3(0, 0, 0) };

      function updateCamera() {
        camera.position.set(
          camState.target.x + camState.dist * Math.cos(camState.pitch) * Math.sin(camState.yaw),
          camState.target.y + camState.dist * Math.sin(camState.pitch),
          camState.target.z + camState.dist * Math.cos(camState.pitch) * Math.cos(camState.yaw)
        );
        camera.lookAt(camState.target);
      }
      updateCamera();

      var cortexShell = buildCortexShell(scene);
      var neuronGroup = new THREE.Group();
      scene.add(neuronGroup);

      var settings = { autoRotate: true, rotateSpeed: 0.08, showLabels: true, showEdges: true, showCortex: true };
      var layoutMode = "brain";
      var nodes = [];
      var nodeById = {};
      var instMesh = null;
      var tractLines = null;
      var tractMat = FG.synapse.createTractMaterial();
      var tractEntries = [];
      var activeFilter = function () { return true; };
      var fireMap = {};
      var clock = new THREE.Clock();
      var vrCtrl = FG.vr ? FG.vr.attach(renderer, scene, camera, pickFromRay) : null;

      // Orbit drag + zoom + click pick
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
          camState.pitch = Math.max(-1.4, Math.min(1.4, camState.pitch + dy * 0.006));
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
        camState.dist = Math.max(6, Math.min(65, camState.dist * (1 + e.deltaY * 0.001)));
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
        if (tractLines) { neuronGroup.remove(tractLines); tractLines.geometry.dispose(); tractLines = null; }

        var items = data.items || [];
        nodes = [];
        nodeById = {};
        var count = Math.min(items.length, 20000);
        if (count === 0) return;

        var geo = new THREE.SphereGeometry(0.32, 12, 10);
        var mat = new THREE.MeshBasicMaterial({ color: 0xffffff });
        instMesh = new THREE.InstancedMesh(geo, mat, count);
        instMesh.instanceMatrix.setUsage(THREE.DynamicDrawUsage);

        var dummy = new THREE.Object3D();
        var col = new THREE.Color();

        for (var i = 0; i < count; i++) {
          var it = items[i];
          var bp = brainPosForItem(it, i);
          var sp = semanticPosForItem(it);
          var reg = REGIONS[it.brain_region] || REGIONS.hippocampus;
          var baseCol = new THREE.Color(reg.color);
          var radius = it.pinned ? 1.45 : (it.lesson_stage === "graduated" ? 1.35 : 0.95);
          if (it.ephemeral) radius = 1.25;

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
          col.copy(baseCol);
          instMesh.setColorAt(i, col);
        }
        instMesh.instanceMatrix.needsUpdate = true;
        if (instMesh.instanceColor) instMesh.instanceColor.needsUpdate = true;
        neuronGroup.add(instMesh);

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
          mid.y += 1.6;
          var curve = new THREE.QuadraticBezierCurve3(a.pos, mid, b.pos);
          var pts = curve.getPoints(14);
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
              var sc = n.visible ? n.radius * (1.0 + boost * 1.15) : 0.0001;
              dummyTick.position.copy(n.pos);
              dummyTick.scale.setScalar(sc);
              dummyTick.updateMatrix();
              instMesh.setMatrixAt(i, dummyTick.matrix);
            }
            if (dirtyColor) {
              tmpColor.copy(n.baseColor).lerp(fire ? fire.color : whiteColor, boost * 0.85);
              instMesh.setColorAt(i, tmpColor);
            }
          }
          if (dirtyMatrix) instMesh.instanceMatrix.needsUpdate = true;
          if (dirtyColor && instMesh.instanceColor) instMesh.instanceColor.needsUpdate = true;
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
            }
          }
          if (instMesh) instMesh.instanceMatrix.needsUpdate = true;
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
          camState.dist = 10.5;
          updateCamera();
        },
        focusRegion: function (regionKey) {
          var r = REGIONS[regionKey];
          if (!r) { camState.target.set(0, 0, 0); camState.dist = 28; }
          else { camState.target.set(r.center[0] * 12, r.center[1] * 12, r.center[2] * 12); camState.dist = 14; }
          updateCamera();
        },
        resetView: function () { camState = { yaw: 0.45, pitch: 0.25, dist: 28, target: new THREE.Vector3(0, 0, 0) }; updateCamera(); },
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
