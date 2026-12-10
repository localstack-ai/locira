/* Meta Quest WebXR support (immersive-vr) for the 3D Memory Universe. */
(function () {
  "use strict";
  var FG = (window.FG = window.FG || {});

  FG.vr = {
    attach: function (renderer, scene, camera, onPickMesh) {
      var btn = document.getElementById("btn-vr");
      if (!renderer || !renderer.xr) return { update: function () {}, showPopup: function () {} };
      renderer.xr.enabled = true;

      // Spatial 3D popup panel for VR mode
      var popCanvas = document.createElement("canvas");
      popCanvas.width = 768; popCanvas.height = 440;
      var popTex = new THREE.CanvasTexture(popCanvas);
      var popMat = new THREE.MeshBasicMaterial({ map: popTex, transparent: true, side: THREE.DoubleSide });
      var popMesh = new THREE.Mesh(new THREE.PlaneGeometry(1.5, 0.86), popMat);
      popMesh.visible = false;
      scene.add(popMesh);

      function showPopup(title, bodyText) {
        if (!renderer.xr.isPresenting) { popMesh.visible = false; return; }
        var ctx = popCanvas.getContext("2d");
        ctx.clearRect(0, 0, 768, 440);
        ctx.fillStyle = "rgba(15, 23, 42, 0.92)";
        ctx.strokeStyle = "rgba(56, 189, 248, 0.7)";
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
        var dir = new THREE.Vector3(0, 0, -1.6).applyQuaternion(camera.quaternion);
        popMesh.position.copy(camera.position).add(dir);
        popMesh.quaternion.copy(camera.quaternion);
        popMesh.visible = true;
      }

      // Controller raycast laser
      var raycaster = new THREE.Raycaster();
      var tempMat = new THREE.Matrix4();
      var controllers = [0, 1].map(function (idx) {
        var c = renderer.xr.getController(idx);
        var geo = new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(0, 0, 0), new THREE.Vector3(0, 0, -24)]);
        c.add(new THREE.Line(geo, new THREE.LineBasicMaterial({ color: 0x38bdf8, transparent: true, opacity: 0.7 })));
        c.addEventListener("selectstart", function () {
          tempMat.identity().extractRotation(c.matrixWorld);
          raycaster.ray.origin.setFromMatrixPosition(c.matrixWorld);
          raycaster.ray.direction.set(0, 0, -1).applyMatrix4(tempMat);
          onPickMesh(raycaster);
        });
        scene.add(c);
        return c;
      });

      if (btn && navigator.xr && navigator.xr.isSessionSupported) {
        navigator.xr.isSessionSupported("immersive-vr").then(function (ok) {
          if (!ok) return;
          btn.classList.remove("hidden");
          btn.onclick = function () {
            if (renderer.xr.isPresenting) {
              var s = renderer.xr.getSession();
              s && s.end();
              return;
            }
            navigator.xr.requestSession("immersive-vr", {
              optionalFeatures: ["local-floor", "bounded-floor", "hand-tracking"],
            }).then(function (session) {
              renderer.xr.setSession(session);
            }).catch(function (e) { console.warn("WebXR session failed:", e); });
          };
        }).catch(function () {});
      }

      return {
        controllers: controllers,
        showPopup: showPopup,
        update: function () {
          if (!renderer.xr.isPresenting && popMesh.visible) popMesh.visible = false;
        },
      };
    },
  };
})();
