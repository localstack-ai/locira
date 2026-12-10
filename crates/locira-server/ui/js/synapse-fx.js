/* GLSL White-Matter Synaptic Pulse Shaders & 4-Phase WebSocket Recall Animator. */
(function () {
  "use strict";
  var FG = (window.FG = window.FG || {});

  FG.synapse = {
    createTractMaterial: function () {
      return new THREE.ShaderMaterial({
        uniforms: {
          uTime: { value: 0.0 },
          uOpacity: { value: 0.24 },
        },
        vertexShader: [
          "attribute float aProgress;",
          "attribute float aPulseStart;",
          "attribute vec3 aBaseColor;",
          "attribute vec3 aPulseColor;",
          "varying float vProgress;",
          "varying float vPulseStart;",
          "varying vec3 vBaseColor;",
          "varying vec3 vPulseColor;",
          "void main() {",
          "  vProgress = aProgress;",
          "  vPulseStart = aPulseStart;",
          "  vBaseColor = aBaseColor;",
          "  vPulseColor = aPulseColor;",
          "  gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);",
          "}",
        ].join("\n"),
        fragmentShader: [
          "uniform float uTime;",
          "uniform float uOpacity;",
          "varying float vProgress;",
          "varying float vPulseStart;",
          "varying vec3 vBaseColor;",
          "varying vec3 vPulseColor;",
          "void main() {",
          "  float alpha = uOpacity;",
          "  vec3 col = vBaseColor;",
          "  if (vPulseStart > 0.0) {",
          "    float dt = uTime - vPulseStart;",
          "    if (dt >= 0.0 && dt <= 1.2) {",
          "      float head = dt / 1.2;",
          "      float d = abs(vProgress - head);",
          "      float glow = exp(-d * 18.0);",
          "      col = mix(col, vPulseColor, clamp(glow * 1.4, 0.0, 1.0));",
          "      alpha = clamp(uOpacity + glow * 0.85, 0.0, 1.0);",
          "    }",
          "  }",
          "  gl_FragColor = vec4(col, alpha);",
          "}",
        ].join("\n"),
        transparent: true,
        depthWrite: false,
        blending: THREE.AdditiveBlending,
      });
    },

    connectStream: function (baseUrl, onEvent) {
      if (!baseUrl) return null;
      var wsUrl = baseUrl.replace(/^http/, "ws") + "/v1/recall/stream";
      var ws = null;
      var closed = false;
      function open() {
        if (closed) return;
        try {
          ws = new WebSocket(wsUrl);
          ws.onmessage = function (ev) {
            try {
              var msg = JSON.parse(ev.data);
              onEvent(msg);
            } catch (e) {}
          };
          ws.onclose = function () {
            if (!closed) setTimeout(open, 2500);
          };
        } catch (e) {}
      }
      open();
      return {
        close: function () { closed = true; if (ws) ws.close(); },
      };
    },
  };
})();
