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
      var getRetrace = opts.getRetrace || function () { return null; };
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
      dockBgCvs.height = 300;
      var dockBgTex = new THREE.CanvasTexture(dockBgCvs);
      var dockStatusText = "Retrace VR Ready — Point & Click ▶ Ride";
      function redrawDockBg(statusLine) {
        if (typeof statusLine === "string") dockStatusText = statusLine;
        var dbCtx = dockBgCvs.getContext("2d");
        dbCtx.clearRect(0, 0, 1024, 300);
        dbCtx.fillStyle = "rgba(7, 11, 22, 0.88)";
        dbCtx.strokeStyle = "rgba(56, 189, 248, 0.40)";
        dbCtx.lineWidth = 4;
        dbCtx.beginPath();
        dbCtx.roundRect(6, 6, 1012, 288, 28);
        dbCtx.fill();
        dbCtx.stroke();

        dbCtx.strokeStyle = "rgba(148, 163, 184, 0.20)";
        dbCtx.lineWidth = 2;
        dbCtx.beginPath();
        dbCtx.moveTo(28, 134);
        dbCtx.lineTo(996, 134);
        dbCtx.stroke();

        dbCtx.fillStyle = "#38bdf8";
        dbCtx.font = "bold 22px sans-serif";
        dbCtx.textAlign = "center";
        dbCtx.textBaseline = "middle";
        dbCtx.fillText(String(dockStatusText || "").slice(0, 74), 512, 266);
        dockBgTex.needsUpdate = true;
      }
      redrawDockBg(dockStatusText);
      var dockBgMesh = new THREE.Mesh(
        new THREE.PlaneGeometry(1.78, 0.45),
        new THREE.MeshBasicMaterial({ map: dockBgTex, transparent: true, side: THREE.DoubleSide, depthWrite: false })
      );
      dockBgMesh.position.set(0, -0.095, 0);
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
      var btnTeam = makeButton(0.225, 0.11, "Regions: ON", {
        accent: "#a855f7",
        onClick: function () {
          var on = toggleTeam();
          btnTeam.userData.vrBtn.redraw(on ? "Regions: ON" : "Regions: OFF", on ? "#a855f7" : "#64748b");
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
          var rt = getRetrace();
          if (rt && rt.stop) rt.stop();
          var s = renderer.xr.getSession();
          if (s) s.end();
        },
      });

      var dockButtons = [btnView, btnCortex, btnTracts, btnTeam, btnRecenter, btnClosePop, btnExitVr];
      dockButtons.forEach(function (b, idx) {
        b.position.set(-0.72 + idx * 0.24, 0.04, 0.015);
        dockGroup.add(b);
      });

      // Second row: Retrace Single-Path Fly-Through controls
      var VR_SPEEDS = [0.1, 0.25, 0.5, 1.0, 1.5];
      var btnRtPrev = makeButton(0.24, 0.105, "◀ Call", {
        accent: "#a855f7",
        onClick: function () {
          var rt = getRetrace();
          if (rt && rt.stepTrace) rt.stepTrace(-1);
          syncRetraceDock();
        },
      });
      var btnRtLines = makeButton(0.28, 0.105, "Lines: ON", {
        accent: "#38bdf8",
        onClick: function () {
          var rt = getRetrace();
          if (rt && rt.toggleInternLines) rt.toggleInternLines();
          syncRetraceDock();
        },
      });
      var btnRtPlay = makeButton(0.26, 0.105, "▶ Ride", {
        accent: "#2dd4bf",
        bg: "rgba(13, 59, 68, 0.92)",
        onClick: function () {
          var rt = getRetrace();
          if (!rt) return;
          if (rt.hasTrace && !rt.hasTrace()) {
            if (rt.loadAndPlayLatest) rt.loadAndPlayLatest();
          } else if (rt.togglePlay) {
            rt.togglePlay();
          }
          syncRetraceDock();
        },
      });
      var btnRtStop = makeButton(0.22, 0.105, "■ Stop", {
        accent: "#fb7185",
        onClick: function () {
          var rt = getRetrace();
          if (rt && rt.stop) rt.stop();
          syncRetraceDock();
        },
      });
      var btnRtSpeed = makeButton(0.23, 0.105, "0.5×", {
        accent: "#facc15",
        onClick: function () {
          var rt = getRetrace();
          if (!rt || !rt.getSpeed || !rt.setSpeed) return;
          var cur = rt.getSpeed();
          var next = VR_SPEEDS[0];
          for (var si = 0; si < VR_SPEEDS.length; si++) {
            if (VR_SPEEDS[si] > cur + 0.03) { next = VR_SPEEDS[si]; break; }
          }
          rt.setSpeed(next);
          syncRetraceDock();
        },
      });
      var btnRtNext = makeButton(0.24, 0.105, "Call ▶", {
        accent: "#a855f7",
        onClick: function () {
          var rt = getRetrace();
          if (rt && rt.stepTrace) rt.stepTrace(1);
          syncRetraceDock();
        },
      });

      var retraceDockButtons = [btnRtPrev, btnRtLines, btnRtPlay, btnRtStop, btnRtSpeed, btnRtNext];
      var rtXs = [-0.69, -0.41, -0.12, 0.14, 0.40, 0.67];
      retraceDockButtons.forEach(function (b, idx) {
        b.position.set(rtXs[idx], -0.115, 0.015);
        dockGroup.add(b);
      });

      function syncRetraceDock() {
        var rt = getRetrace();
        if (!rt || !rt.getStatus) return;
        var s = rt.getStatus();
        btnRtLines.userData.vrBtn.redraw(
          s.showInternLines !== false ? "Lines: ON" : "Lines: OFF",
          s.showInternLines !== false ? "#38bdf8" : "#64748b"
        );
        btnRtPlay.userData.vrBtn.redraw(
          s.playing ? "⏸ Pause" : "▶ Ride",
          s.playing ? "#facc15" : "#2dd4bf"
        );
        var spd = Number(s.speed || 0.5);
        btnRtSpeed.userData.vrBtn.redraw((spd < 1 ? spd.toFixed(2).replace(/0$/, "") : spd.toFixed(1).replace(/\.0$/, "")) + "×");
        if (s.query) {
          var stopInfo = s.stopCount ? (" · " + Math.max(1, s.stopIndex + 1) + "/" + s.stopCount) : "";
          redrawDockBg("[PFC Finalists] " + s.query.slice(0, 32) + stopInfo);
        } else {
          redrawDockBg("Retrace VR Ready — Point & Click ▶ Ride");
        }
      }

      function syncDockLabels() {
        var st = getState();
        btnView.userData.vrBtn.redraw(st.layoutMode === "semantic" ? "View: Semantic" : "View: Brain");
        btnCortex.userData.vrBtn.redraw(st.showCortex ? "Cortex: ON" : "Cortex: OFF", st.showCortex ? "#60a5fa" : "#64748b");
        btnTracts.userData.vrBtn.redraw(st.showEdges ? "Tracts: ON" : "Tracts: OFF", st.showEdges ? "#34d399" : "#64748b");
        btnTeam.userData.vrBtn.redraw(st.showTeam ? "Regions: ON" : "Regions: OFF", st.showTeam ? "#a855f7" : "#64748b");
        syncRetraceDock();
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
        var list = dockGroup.visible ? dockButtons.concat(retraceDockButtons) : [];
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
      var vrRideActive = false;
      var vrRideOffset = new THREE.Vector3(0, 0, 0);
      var rideTargetPos = new THREE.Vector3();
      var dockTargetPos = new THREE.Vector3();
      var rideWorldLocal = new THREE.Vector3();

      return {
        controllers: controllers,
        showPopup: showPopup,
        syncRetraceDock: syncRetraceDock,
        update: function (dt) {
          if (!renderer.xr.isPresenting) {
            if (popGroup.visible) popGroup.visible = false;
            if (dockGroup.visible) dockGroup.visible = false;
            vrRideActive = false;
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
          var rt = getRetrace();
          var ridingNow = !!(rt && rt.isVrRiding && rt.isVrRiding());

          if (ridingNow) {
            if (!vrRideActive) {
              vrRideActive = true;
              vrRideOffset.set(0, 0, 0);
              syncRetraceDock();
            }
            // Cathedral walk-inside scale (level horizon, zero pitch/roll nausea, exponential smoothing)
            var cathedralScale = Math.min(0.68, 4.4 / Math.max(6.2, getScale()));
            var curScale = worldGroup.scale.x;
            var scaleAlpha = 1.0 - Math.exp(-3.2 * step);
            var nextScale = curScale + (cathedralScale - curScale) * scaleAlpha;
            worldGroup.scale.setScalar(nextScale);

            var hp = getHeadPose();
            var pLocal = rt.getRideLocalPosition ? rt.getRideLocalPosition() : null;
            if (pLocal) {
              rideWorldLocal.copy(pLocal).multiplyScalar(nextScale).applyQuaternion(worldGroup.quaternion);
              rideTargetPos.copy(hp.pos).sub(rideWorldLocal).add(vrRideOffset);
              rideTargetPos.y -= 0.06;
              worldGroup.position.lerp(rideTargetPos, 1.0 - Math.exp(-4.5 * step));
            }

            // Keep dock softly accessible below waist level during VR ride
            var fwd = new THREE.Vector3(0, 0, -1).applyQuaternion(hp.quat);
            fwd.y = 0;
            if (fwd.lengthSq() < 0.001) fwd.set(0, 0, -1);
            fwd.normalize();
            var yaw = Math.atan2(-fwd.x, -fwd.z);
            dockTargetPos.copy(hp.pos).addScaledVector(fwd, 1.08);
            dockTargetPos.y = hp.pos.y - 0.56;
            dockGroup.position.lerp(dockTargetPos, 1.0 - Math.exp(-4.0 * step));
            dockGroup.rotation.set(0, yaw, 0);
            dockGroup.rotateX(-0.46);
            syncRetraceDock();
          } else if (vrRideActive) {
            vrRideActive = false;
            vrRideOffset.set(0, 0, 0);
            placeStageInFrontOfHead(true);
            syncRetraceDock();
          }

          var session = renderer.xr.getSession();
          if (!session || !session.inputSources) return;

          // Quest controller inputs:
          // Left Stick: move X/Z (hold Grip for height Y) | Right Stick: orbit Y & scale (or ride speed when riding)
          // B/Y (buttons[5]): close card or stop VR ride | X/A (buttons[4]): toggle Brain <-> Semantic view
          for (var i = 0; i < session.inputSources.length; i++) {
            var src = session.inputSources[i];
            var gp = src.gamepad;
            if (!gp) continue;

            var handKey = src.handedness || ("h" + i);
            var btns = gp.buttons || [];
            var b4 = !!(btns[4] && btns[4].pressed);
            var b5 = !!(btns[5] && btns[5].pressed);
            if (b5 && !prevBtnState[handKey + "_5"]) {
              if (ridingNow && rt && rt.stop) {
                rt.stop();
                syncRetraceDock();
              } else {
                popGroup.visible = false;
              }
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
            if (ridingNow) {
              if (src.handedness === "left") {
                vrRideOffset.x -= ax * 1.15 * step;
                if (gripHeld) vrRideOffset.y -= ay * 1.05 * step;
                else vrRideOffset.z -= ay * 1.15 * step;
              } else {
                worldGroup.rotation.y += ax * 1.10 * step;
                if (Math.abs(ay) > 0.22 && rt && rt.getSpeed && rt.setSpeed) {
                  rt.setSpeed(Math.max(0.1, Math.min(2.0, rt.getSpeed() - ay * 0.95 * step)));
                }
              }
              continue;
            }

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
