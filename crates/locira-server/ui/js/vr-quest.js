/* Meta Quest 3 WebXR support (immersive-vr + immersive-ar Passthrough) with 3D Control Dock, closeable cards, & controller shortcuts. */
(function () {
  "use strict";
  var FG = (window.FG = window.FG || {});

  FG.vr = {
    attach: function (renderer, scene, camera, onPickMesh, opts) {
      opts = opts || {};
      var worldGroup = opts.worldGroup || scene;
      var getScale = opts.getScale || function () { return 6.8; };
      var getState = opts.getState || function () { return { layoutMode: "brain", showCortex: true, showEdges: true, showTeam: true }; };
      var toggleLayout = opts.toggleLayout || function () { return "brain"; };
      var toggleCortex = opts.toggleCortex || function () { return true; };
      var toggleEdges = opts.toggleEdges || function () { return true; };
      var toggleTeam = opts.toggleTeam || function () { return true; };
      var restoreEnv = opts.restoreEnv || function () {};
      var btnVr = document.getElementById("btn-vr");
      var btnMr = document.getElementById("btn-mr");
      if (!renderer || !renderer.xr) return { update: function () {}, showPopup: function () {} };
      renderer.xr.enabled = true;

      function makeButton(w, h, initLabel, optsBtn) {
        optsBtn = optsBtn || {};
        var cvs = document.createElement("canvas");
        cvs.width = 256;
        cvs.height = 96;
        var tex = new THREE.CanvasTexture(cvs);
        var mat = new THREE.MeshBasicMaterial({ map: tex, transparent: true, side: THREE.DoubleSide, depthWrite: false });
        var mesh = new THREE.Mesh(new THREE.PlaneGeometry(w, h), mat);
        var state = {
          label: initLabel,
          accent: optsBtn.accent || "#38bdf8",
          bg: optsBtn.bg || "rgba(15, 23, 42, 0.90)",
          hovered: false,
          onClick: optsBtn.onClick || function () {},
        };

        function redraw(newLabel, newAccent) {
          if (typeof newLabel === "string") state.label = newLabel;
          if (typeof newAccent === "string") state.accent = newAccent;
          var ctx = cvs.getContext("2d");
          ctx.clearRect(0, 0, 256, 96);
          ctx.fillStyle = state.hovered ? "rgba(30, 41, 59, 0.96)" : state.bg;
          ctx.strokeStyle = state.accent;
          ctx.lineWidth = state.hovered ? 6 : 4;
          ctx.beginPath();
          ctx.roundRect(6, 6, 244, 84, 22);
          ctx.fill();
          ctx.stroke();
          ctx.fillStyle = state.hovered ? "#ffffff" : "#e2e8f0";
          ctx.font = "bold 26px sans-serif";
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          ctx.fillText(state.label, 128, 49);
          tex.needsUpdate = true;
        }

        redraw(initLabel, state.accent);
        mesh.userData.vrBtn = {
          redraw: redraw,
          setHover: function (hVal) {
            if (state.hovered !== hVal) {
              state.hovered = hVal;
              mesh.scale.setScalar(hVal ? 1.07 : 1.0);
              redraw();
            }
          },
          click: function () { state.onClick(); },
        };
        return mesh;
      }

      // Closeable Spatial 3D Memory Card for VR/MR mode
      var popGroup = new THREE.Group();
      popGroup.visible = false;
      scene.add(popGroup);

      var popCanvas = document.createElement("canvas");
      popCanvas.width = 768;
      popCanvas.height = 440;
      var popTex = new THREE.CanvasTexture(popCanvas);
      var popMat = new THREE.MeshBasicMaterial({ map: popTex, transparent: true, side: THREE.DoubleSide, depthWrite: false });
      var popMesh = new THREE.Mesh(new THREE.PlaneGeometry(1.18, 0.68), popMat);
      popGroup.add(popMesh);

      var popCloseBtn = makeButton(0.24, 0.09, "✕ Close", {
        accent: "#fb7185",
        bg: "rgba(69, 10, 26, 0.92)",
        onClick: function () { popGroup.visible = false; },
      });
      popCloseBtn.position.set(0.44, 0.27, 0.015);
      popGroup.add(popCloseBtn);

      function getHeadPose() {
        var headCam = renderer.xr.getCamera ? renderer.xr.getCamera() : camera;
        var pos = new THREE.Vector3();
        var quat = new THREE.Quaternion();
        headCam.getWorldPosition(pos);
        headCam.getWorldQuaternion(quat);
        return { pos: pos, quat: quat };
      }

      function showPopup(title, bodyText, region, kind) {
        if (!renderer.xr.isPresenting) { popGroup.visible = false; return; }
        var ctx = popCanvas.getContext("2d");
        ctx.clearRect(0, 0, 768, 440);
        ctx.fillStyle = "rgba(10, 15, 30, 0.94)";
        ctx.strokeStyle = "rgba(56, 189, 248, 0.80)";
        ctx.lineWidth = 4;
        ctx.beginPath();
        ctx.roundRect(8, 8, 752, 424, 24);
        ctx.fill();
        ctx.stroke();

        var metaTag = [region || "memory", kind || "fact"].join("  ·  ").toUpperCase();
        ctx.fillStyle = "#94a3b8";
        ctx.font = "bold 18px sans-serif";
        ctx.fillText(metaTag, 34, 48);

        ctx.fillStyle = "#38bdf8";
        ctx.font = "bold 28px sans-serif";
        ctx.fillText(String(title || "Memory").slice(0, 38), 34, 92);

        ctx.fillStyle = "#e2e8f0";
        ctx.font = "22px sans-serif";
        var words = String(bodyText || "").split(/\s+/);
        var line = "", y = 142;
        for (var i = 0; i < words.length && y < 405; i++) {
          var test = line ? line + " " + words[i] : words[i];
          if (ctx.measureText(test).width > 692) {
            ctx.fillText(line, 34, y);
            line = words[i];
            y += 32;
          } else {
            line = test;
          }
        }
        if (line && y < 405) ctx.fillText(line, 34, y);
        popTex.needsUpdate = true;

        var hp = getHeadPose();
        var forward = new THREE.Vector3(0, 0, -1.30).applyQuaternion(hp.quat);
        popGroup.position.copy(hp.pos).add(forward);
        popGroup.quaternion.copy(hp.quat);
        popGroup.visible = true;
      }

      // Floating 3D Control Dock (visible only inside Quest VR/MR)
      var dockGroup = new THREE.Group();
      dockGroup.visible = false;
      scene.add(dockGroup);

      var dockBgCvs = document.createElement("canvas");
      dockBgCvs.width = 1024;
      dockBgCvs.height = 160;
      var dbCtx = dockBgCvs.getContext("2d");
      dbCtx.fillStyle = "rgba(7, 11, 22, 0.84)";
      dbCtx.strokeStyle = "rgba(56, 189, 248, 0.35)";
      dbCtx.lineWidth = 4;
      dbCtx.beginPath();
      dbCtx.roundRect(6, 6, 1012, 148, 28);
      dbCtx.fill();
      dbCtx.stroke();
      var dockBgMesh = new THREE.Mesh(
        new THREE.PlaneGeometry(1.74, 0.23),
        new THREE.MeshBasicMaterial({ map: new THREE.CanvasTexture(dockBgCvs), transparent: true, side: THREE.DoubleSide, depthWrite: false })
      );
      dockGroup.add(dockBgMesh);

      var btnView = makeButton(0.225, 0.11, "View: Brain", {
        accent: "#38bdf8",
        onClick: function () {
          var mode = toggleLayout();
          btnView.userData.vrBtn.redraw(mode === "semantic" ? "View: Semantic" : "View: Brain");
        },
      });
      var btnCortex = makeButton(0.225, 0.11, "Cortex: ON", {
        accent: "#60a5fa",
        onClick: function () {
          var on = toggleCortex();
          btnCortex.userData.vrBtn.redraw(on ? "Cortex: ON" : "Cortex: OFF", on ? "#60a5fa" : "#64748b");
        },
      });
      var btnTracts = makeButton(0.225, 0.11, "Tracts: ON", {
        accent: "#34d399",
        onClick: function () {
          var on = toggleEdges();
          btnTracts.userData.vrBtn.redraw(on ? "Tracts: ON" : "Tracts: OFF", on ? "#34d399" : "#64748b");
        },
      });
      var btnTeam = makeButton(0.225, 0.11, "Team: ON", {
        accent: "#a855f7",
        onClick: function () {
          var on = toggleTeam();
          btnTeam.userData.vrBtn.redraw(on ? "Team: ON" : "Team: OFF", on ? "#a855f7" : "#64748b");
        },
      });
      var btnRecenter = makeButton(0.225, 0.11, "Recenter", {
        accent: "#facc15",
        onClick: function () { placeStageInFrontOfHead(true); },
      });
      var btnClosePop = makeButton(0.225, 0.11, "Close Card", {
        accent: "#94a3b8",
        onClick: function () { popGroup.visible = false; },
      });
      var btnExitVr = makeButton(0.225, 0.11, "Exit VR", {
        accent: "#f43f5e",
        bg: "rgba(69, 10, 26, 0.92)",
        onClick: function () {
          var s = renderer.xr.getSession();
          if (s) s.end();
        },
      });

      var dockButtons = [btnView, btnCortex, btnTracts, btnTeam, btnRecenter, btnClosePop, btnExitVr];
      dockButtons.forEach(function (b, idx) {
        b.position.set(-0.72 + idx * 0.24, 0, 0.015);
        dockGroup.add(b);
      });

      function syncDockLabels() {
        var st = getState();
        btnView.userData.vrBtn.redraw(st.layoutMode === "semantic" ? "View: Semantic" : "View: Brain");
        btnCortex.userData.vrBtn.redraw(st.showCortex ? "Cortex: ON" : "Cortex: OFF", st.showCortex ? "#60a5fa" : "#64748b");
        btnTracts.userData.vrBtn.redraw(st.showEdges ? "Tracts: ON" : "Tracts: OFF", st.showEdges ? "#34d399" : "#64748b");
        btnTeam.userData.vrBtn.redraw(st.showTeam ? "Team: ON" : "Team: OFF", st.showTeam ? "#a855f7" : "#64748b");
      }

      function placeStageInFrontOfHead(useCurrentHead) {
        var xrScale = Math.min(0.16, 0.95 / Math.max(6.2, getScale()));
        if (!useCurrentHead) {
          worldGroup.scale.setScalar(xrScale);
          worldGroup.position.set(0, 1.32, -1.65);
          worldGroup.rotation.set(0, 0, 0);
          dockGroup.position.set(0, 0.78, -1.16);
          dockGroup.rotation.set(-0.38, 0, 0);
          return;
        }
        var hp = getHeadPose();
        var fwd = new THREE.Vector3(0, 0, -1).applyQuaternion(hp.quat);
        fwd.y = 0;
        if (fwd.lengthSq() < 0.001) fwd.set(0, 0, -1);
        fwd.normalize();
        var yaw = Math.atan2(-fwd.x, -fwd.z);

        worldGroup.scale.setScalar(xrScale);
        worldGroup.position.copy(hp.pos).addScaledVector(fwd, 1.65);
        worldGroup.position.y = hp.pos.y - 0.05;
        worldGroup.rotation.set(0, yaw, 0);

        dockGroup.position.copy(hp.pos).addScaledVector(fwd, 1.15);
        dockGroup.position.y = hp.pos.y - 0.48;
        dockGroup.rotation.set(0, yaw, 0);
        dockGroup.rotateX(-0.38);
      }

      function activeUiButtons() {
        var list = dockGroup.visible ? dockButtons.slice() : [];
        if (popGroup.visible) list.push(popCloseBtn);
        return list;
      }

      // Controller raycast lasers (Quest Touch Plus / hand pinch selectstart)
      var raycaster = new THREE.Raycaster();
      var tempMat = new THREE.Matrix4();
      var controllers = [0, 1].map(function (idx) {
        var c = renderer.xr.getController(idx);
        var geo = new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(0, 0, 0), new THREE.Vector3(0, 0, -1)]);
        var laser = new THREE.Line(geo, new THREE.LineBasicMaterial({ color: 0x38bdf8, transparent: true, opacity: 0.78 }));
        laser.scale.z = 24;
        c.add(laser);
        c.userData.laser = laser;
        c.addEventListener("selectstart", function () {
          tempMat.identity().extractRotation(c.matrixWorld);
          raycaster.ray.origin.setFromMatrixPosition(c.matrixWorld);
          raycaster.ray.direction.set(0, 0, -1).applyMatrix4(tempMat);

          var uiHits = raycaster.intersectObjects(activeUiButtons(), false);
          if (uiHits.length && uiHits[0].object.userData.vrBtn) {
            uiHits[0].object.userData.vrBtn.click();
            return;
          }
          onPickMesh(raycaster);
        });
        scene.add(c);
        return c;
      });

      function enterSession(mode) {
        if (renderer.xr.isPresenting) {
          var cur = renderer.xr.getSession();
          if (cur) cur.end();
          return;
        }
        navigator.xr.requestSession(mode, {
          optionalFeatures: ["local-floor", "bounded-floor", "hand-tracking"],
        }).then(function (session) {
          if (mode === "immersive-ar") {
            scene.background = null;
            scene.fog = null;
            renderer.setClearAlpha(0);
          }
          placeStageInFrontOfHead(false);
          syncDockLabels();
          dockGroup.visible = true;

          session.addEventListener("end", function () {
            worldGroup.scale.setScalar(1.0);
            worldGroup.position.set(0, 0, 0);
            worldGroup.rotation.set(0, 0, 0);
            popGroup.visible = false;
            dockGroup.visible = false;
            restoreEnv();
          });
          renderer.xr.setSession(session);
        }).catch(function (e) {
          console.warn("WebXR session failed (" + mode + "):", e);
        });
      }

      if (navigator.xr && navigator.xr.isSessionSupported) {
        if (btnVr) {
          navigator.xr.isSessionSupported("immersive-vr").then(function (ok) {
            if (!ok) return;
            btnVr.classList.remove("hidden");
            btnVr.onclick = function () { enterSession("immersive-vr"); };
          }).catch(function () {});
        }
        if (btnMr) {
          navigator.xr.isSessionSupported("immersive-ar").then(function (ok) {
            if (!ok) return;
            btnMr.classList.remove("hidden");
            btnMr.onclick = function () { enterSession("immersive-ar"); };
          }).catch(function () {});
        }
      } else if (!window.isSecureContext && /OculusBrowser|Quest|VR/i.test(navigator.userAgent || "") && btnVr) {
        btnVr.textContent = "VR (Needs HTTPS)";
        btnVr.classList.remove("hidden");
        btnVr.onclick = function () {
          alert(
            "Meta Quest Browser hides WebXR over plain http:// LAN URLs.\n\n" +
            "Run ./scripts/start-vr-https.sh and open https://" + (window.location.hostname || "your-lan-ip") + ":8778 on your Quest 3 to enable Enter VR and Enter MR."
          );
        };
      }

      var prevBtnState = {};

      return {
        controllers: controllers,
        showPopup: showPopup,
        update: function (dt) {
          if (!renderer.xr.isPresenting) {
            if (popGroup.visible) popGroup.visible = false;
            if (dockGroup.visible) dockGroup.visible = false;
            return;
          }

          // Update hover states + laser clamp across active VR UI buttons
          var uiBtns = activeUiButtons();
          var hoveredSet = {};
          controllers.forEach(function (c) {
            tempMat.identity().extractRotation(c.matrixWorld);
            raycaster.ray.origin.setFromMatrixPosition(c.matrixWorld);
            raycaster.ray.direction.set(0, 0, -1).applyMatrix4(tempMat);
            var hits = raycaster.intersectObjects(uiBtns, false);
            if (hits.length) {
              hoveredSet[hits[0].object.uuid] = true;
              if (c.userData.laser) c.userData.laser.scale.z = Math.max(0.2, hits[0].distance);
            } else if (c.userData.laser) {
              c.userData.laser.scale.z = 24;
            }
          });
          uiBtns.forEach(function (b) {
            if (b.userData.vrBtn) b.userData.vrBtn.setHover(!!hoveredSet[b.uuid]);
          });

          var step = Math.min(0.05, dt || 0.016);
          var session = renderer.xr.getSession();
          if (!session || !session.inputSources) return;

          // Quest controller inputs:
          // Left Stick: move X/Z (hold Grip for height Y) | Right Stick: orbit Y & scale
          // B/Y (buttons[5]): close card | X/A (buttons[4]): toggle Brain <-> Semantic view
          for (var i = 0; i < session.inputSources.length; i++) {
            var src = session.inputSources[i];
            var gp = src.gamepad;
            if (!gp) continue;

            var handKey = src.handedness || ("h" + i);
            var btns = gp.buttons || [];
            var b4 = !!(btns[4] && btns[4].pressed);
            var b5 = !!(btns[5] && btns[5].pressed);
            if (b5 && !prevBtnState[handKey + "_5"]) {
              popGroup.visible = false;
            }
            if (b4 && !prevBtnState[handKey + "_4"]) {
              var nextMode = toggleLayout();
              btnView.userData.vrBtn.redraw(nextMode === "semantic" ? "View: Semantic" : "View: Brain");
            }
            prevBtnState[handKey + "_4"] = b4;
            prevBtnState[handKey + "_5"] = b5;

            if (!gp.axes || gp.axes.length < 4) continue;
            var ax = gp.axes[2] || 0;
            var ay = gp.axes[3] || 0;
            if (Math.abs(ax) < 0.14) ax = 0;
            if (Math.abs(ay) < 0.14) ay = 0;
            if (!ax && !ay) continue;

            var gripHeld = !!(btns[1] && btns[1].pressed);
            if (src.handedness === "left") {
              worldGroup.position.x += ax * 1.45 * step;
              if (gripHeld) {
                worldGroup.position.y -= ay * 1.25 * step;
              } else {
                worldGroup.position.z += ay * 1.45 * step;
              }
            } else {
              worldGroup.rotation.y += ax * 1.65 * step;
              var curS = worldGroup.scale.x;
              var nextS = Math.max(0.03, Math.min(0.65, curS * (1.0 - ay * 1.25 * step)));
              worldGroup.scale.setScalar(nextS);
            }
          }
        },
      };
    },
  };
})();
