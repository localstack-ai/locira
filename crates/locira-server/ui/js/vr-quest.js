/* Meta Quest 3 WebXR support (immersive-vr + immersive-ar Passthrough) with thumbstick controls & 3D spatial popups. */
(function () {
  "use strict";
  var FG = (window.FG = window.FG || {});

  FG.vr = {
    attach: function (renderer, scene, camera, onPickMesh, opts) {
      opts = opts || {};
      var worldGroup = opts.worldGroup || scene;
      var getScale = opts.getScale || function () { return 6.8; };
      var restoreEnv = opts.restoreEnv || function () {};
      var btnVr = document.getElementById("btn-vr");
      var btnMr = document.getElementById("btn-mr");
      if (!renderer || !renderer.xr) return { update: function () {}, showPopup: function () {} };
      renderer.xr.enabled = true;

      // Spatial 3D popup panel for VR/MR mode
      var popCanvas = document.createElement("canvas");
      popCanvas.width = 768; popCanvas.height = 440;
      var popTex = new THREE.CanvasTexture(popCanvas);
      var popMat = new THREE.MeshBasicMaterial({ map: popTex, transparent: true, side: THREE.DoubleSide });
      var popMesh = new THREE.Mesh(new THREE.PlaneGeometry(1.15, 0.66), popMat);
      popMesh.visible = false;
      scene.add(popMesh);

      function showPopup(title, bodyText) {
        if (!renderer.xr.isPresenting) { popMesh.visible = false; return; }
        var ctx = popCanvas.getContext("2d");
        ctx.clearRect(0, 0, 768, 440);
        ctx.fillStyle = "rgba(15, 23, 42, 0.92)";
        ctx.strokeStyle = "rgba(56, 189, 248, 0.78)";
        ctx.lineWidth = 4;
        ctx.beginPath();
        ctx.roundRect(8, 8, 752, 424, 24);
        ctx.fill();
        ctx.stroke();
        ctx.fillStyle = "#38bdf8";
        ctx.font = "bold 28px sans-serif";
        ctx.fillText(String(title || "Memory").slice(0, 44), 34, 62);
        ctx.fillStyle = "#e2e8f0";
        ctx.font = "22px sans-serif";
        var words = String(bodyText || "").split(/\s+/);
        var line = "", y = 114;
        for (var i = 0; i < words.length && y < 400; i++) {
          var test = line ? line + " " + words[i] : words[i];
          if (ctx.measureText(test).width > 690) {
            ctx.fillText(line, 34, y);
            line = words[i];
            y += 32;
          } else {
            line = test;
          }
        }
        if (line && y < 400) ctx.fillText(line, 34, y);
        popTex.needsUpdate = true;

        var headCam = renderer.xr.getCamera ? renderer.xr.getCamera() : camera;
        var headPos = new THREE.Vector3();
        var headQuat = new THREE.Quaternion();
        headCam.getWorldPosition(headPos);
        headCam.getWorldQuaternion(headQuat);
        var forward = new THREE.Vector3(0, 0, -1.35).applyQuaternion(headQuat);
        popMesh.position.copy(headPos).add(forward);
        popMesh.quaternion.copy(headQuat);
        popMesh.visible = true;
      }

      // Controller raycast lasers (Quest Touch Plus / hand pinch selectstart)
      var raycaster = new THREE.Raycaster();
      var tempMat = new THREE.Matrix4();
      var controllers = [0, 1].map(function (idx) {
        var c = renderer.xr.getController(idx);
        var geo = new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(0, 0, 0), new THREE.Vector3(0, 0, -24)]);
        c.add(new THREE.Line(geo, new THREE.LineBasicMaterial({ color: 0x38bdf8, transparent: true, opacity: 0.78 })));
        c.addEventListener("selectstart", function () {
          tempMat.identity().extractRotation(c.matrixWorld);
          raycaster.ray.origin.setFromMatrixPosition(c.matrixWorld);
          raycaster.ray.direction.set(0, 0, -1).applyMatrix4(tempMat);
          onPickMesh(raycaster);
        });
        scene.add(c);
        return c;
      });

      var activeMode = null;

      function enterSession(mode) {
        if (renderer.xr.isPresenting) {
          var cur = renderer.xr.getSession();
          if (cur) cur.end();
          return;
        }
        activeMode = mode;
        navigator.xr.requestSession(mode, {
          optionalFeatures: ["local-floor", "bounded-floor", "hand-tracking"],
        }).then(function (session) {
          if (mode === "immersive-ar") {
            scene.background = null;
            scene.fog = null;
            renderer.setClearAlpha(0);
          }
          // Shrink brain hologram onto a comfortable ~1m tabletop/room-scale span in front of the headset
          var xrScale = Math.min(0.16, 0.95 / Math.max(6.2, getScale()));
          worldGroup.scale.setScalar(xrScale);
          worldGroup.position.set(0, 1.32, -1.65);
          worldGroup.rotation.set(0, 0, 0);

          session.addEventListener("end", function () {
            activeMode = null;
            worldGroup.scale.setScalar(1.0);
            worldGroup.position.set(0, 0, 0);
            worldGroup.rotation.set(0, 0, 0);
            popMesh.visible = false;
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

      return {
        controllers: controllers,
        showPopup: showPopup,
        update: function (dt) {
          if (!renderer.xr.isPresenting) {
            if (popMesh.visible) popMesh.visible = false;
            return;
          }
          var step = Math.min(0.05, dt || 0.016);
          var session = renderer.xr.getSession();
          if (!session || !session.inputSources) return;

          // Quest Touch thumbstick navigation: left stick translates X/Z, right stick orbits Y & scales hologram
          for (var i = 0; i < session.inputSources.length; i++) {
            var src = session.inputSources[i];
            if (!src.gamepad || !src.gamepad.axes || src.gamepad.axes.length < 4) continue;
            var ax = src.gamepad.axes[2] || 0;
            var ay = src.gamepad.axes[3] || 0;
            if (Math.abs(ax) < 0.14) ax = 0;
            if (Math.abs(ay) < 0.14) ay = 0;
            if (!ax && !ay) continue;

            if (src.handedness === "left") {
              worldGroup.position.x += ax * 1.45 * step;
              worldGroup.position.z += ay * 1.45 * step;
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
