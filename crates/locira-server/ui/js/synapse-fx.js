/* GLSL Translucent Axon Tubes, Biological Neurons, Hologram Team & WebSocket Recall Animator. */
(function () {
  "use strict";
  var FG = (window.FG = window.FG || {});

  FG.synapse = {
    createAxonTubeMaterial: function () {
      return new THREE.ShaderMaterial({
        uniforms: {
          uTime: { value: 0.0 },
          uSearchFocus: { value: 0.0 },
          uBaseOpacity: { value: 0.13 },
          uSolidMode: { value: 0.0 },
        },
        vertexShader: [
          "attribute float aProgress;",
          "attribute float aPulseStart;",
          "attribute float aPulseDur;",
          "attribute float aFadeStart;",
          "attribute float aPulseDir;",
          "attribute vec3 aBaseColor;",
          "attribute vec3 aPulseColor;",
          "attribute float aLit;",
          "varying float vProgress;",
          "varying float vPulseStart;",
          "varying float vPulseDur;",
          "varying float vFadeStart;",
          "varying float vPulseDir;",
          "varying vec3 vBaseColor;",
          "varying vec3 vPulseColor;",
          "varying float vLit;",
          "varying vec3 vNormalView;",
          "varying vec3 vViewDir;",
          "void main() {",
          "  vProgress = aProgress;",
          "  vPulseStart = aPulseStart;",
          "  vPulseDur = aPulseDur;",
          "  vFadeStart = aFadeStart;",
          "  vPulseDir = aPulseDir;",
          "  vBaseColor = aBaseColor;",
          "  vPulseColor = aPulseColor;",
          "  vLit = aLit;",
          "  vec4 mvPos = modelViewMatrix * vec4(position, 1.0);",
          "  vNormalView = normalize(normalMatrix * normal);",
          "  vViewDir = normalize(-mvPos.xyz);",
          "  gl_Position = projectionMatrix * mvPos;",
          "}",
        ].join("\n"),
        fragmentShader: [
          "uniform float uTime;",
          "uniform float uSearchFocus;",
          "uniform float uBaseOpacity;",
          "uniform float uSolidMode;",
          "varying float vProgress;",
          "varying float vPulseStart;",
          "varying float vPulseDur;",
          "varying float vFadeStart;",
          "varying float vPulseDir;",
          "varying vec3 vBaseColor;",
          "varying vec3 vPulseColor;",
          "varying float vLit;",
          "varying vec3 vNormalView;",
          "varying vec3 vViewDir;",
          "void main() {",
          "  vec3 N = normalize(vNormalView);",
          "  vec3 V = normalize(vViewDir);",
          "  float ndotv = clamp(abs(dot(N, V)), 0.0, 1.0);",
          "  float sheath = pow(1.0 - ndotv, 1.45);",
          "  float lumen = 0.20 + 0.65 * sheath;",
          "  float frozenDim = (uSearchFocus > 0.5 && vLit < 0.5) ? 1.0 : 0.0;",
          "  if (frozenDim > 0.5) {",
          "    vec3 dimCol = vec3(0.10, 0.17, 0.30) * (0.4 + 0.6 * sheath);",
          "    gl_FragColor = vec4(dimCol, 0.035 + 0.025 * sheath);",
          "    return;",
          "  }",
          "  vec3 col = vBaseColor * lumen;",
          "  float alpha = uBaseOpacity * (0.48 + 0.92 * sheath);",
          "  if (uSolidMode > 0.5) {",
          "    float solidShade = 0.58 + 0.42 * ndotv;",
          "    col = vBaseColor * solidShade;",
          "    alpha = 0.94;",
          "  }",
          "  if (vLit > 0.5) {",
          "    float dir = vPulseDir >= 0.0 ? 1.0 : -1.0;",
          "    float flow = 0.5 + 0.5 * sin((vProgress * dir * 14.0) - uTime * 4.8);",
          "    col = mix(col, vPulseColor * (0.85 + 0.45 * sheath), 0.72 + 0.22 * flow);",
          "    alpha = clamp(max(alpha, 0.46 + 0.44 * sheath + 0.14 * flow), 0.0, 0.94);",
          "  }",
          "  if (vPulseStart >= 0.0) {",
          "    float dur = max(0.08, vPulseDur);",
          "    float dt = uTime - vPulseStart;",
          "    float fadeStart = vFadeStart >= 0.0 ? vFadeStart : (vPulseStart + dur);",
          "    float fadeDur = 2.0;",
          "    if (dt >= 0.0 && uTime <= fadeStart + fadeDur) {",
          "      float dir = vPulseDir >= 0.0 ? 1.0 : -1.0;",
          "      float fade = uTime <= fadeStart ? 1.0 : pow(clamp(1.0 - (uTime - fadeStart) / fadeDur, 0.0, 1.0), 1.4);",
          "      float pathGlow = 0.0;",
          "      float headGlow = 0.0;",
          "      if (dt <= dur) {",
          "        float tNorm = dt / dur;",
          "        float head = dir > 0.0 ? tNorm : (1.0 - tNorm);",
          "        float dHead = abs(vProgress - head);",
          "        headGlow = exp(-pow(dHead * 14.0, 2.0));",
          "        float behind = (vProgress - head) * (-dir);",
          "        if (behind >= 0.0) pathGlow = 0.85;",
          "      } else {",
          "        pathGlow = 0.85;",
          "      }",
          "      float streak = clamp((headGlow * 1.45 + pathGlow * 0.92) * fade, 0.0, 1.45);",
          "      vec3 hotCol = mix(vPulseColor * 1.25, vec3(1.0, 1.0, 1.0), clamp(headGlow * 0.82, 0.0, 0.88));",
          "      col = mix(col, hotCol, clamp(streak, 0.0, 1.0));",
          "      alpha = clamp(alpha + streak * 0.88, 0.0, 1.0);",
          "    }",
          "  }",
          "  gl_FragColor = vec4(col, alpha);",
          "}",
        ].join("\n"),
        transparent: true,
        depthWrite: false,
        blending: THREE.AdditiveBlending,
        side: THREE.DoubleSide,
      });
    },

    createTractMaterial: function () {
      return FG.synapse.createAxonTubeMaterial();
    },

    createNeuronMaterial: function () {
      return new THREE.ShaderMaterial({
        uniforms: {
          uTime: { value: 0.0 },
          uSearchFocus: { value: 0.0 },
        },
        vertexShader: [
          "uniform float uTime;",
          "uniform float uSearchFocus;",
          "attribute float aPart;",
          "attribute vec3 aColor;",
          "attribute float aFire;",
          "attribute vec3 aFireColor;",
          "attribute float aFrozen;",
          "attribute float aPhase;",
          "varying float vPart;",
          "varying vec3 vColor;",
          "varying float vFire;",
          "varying vec3 vFireColor;",
          "varying float vFrozen;",
          "varying vec3 vNormalView;",
          "varying vec3 vViewDir;",
          "void main() {",
          "  vPart = aPart;",
          "  vColor = aColor;",
          "  vFire = aFire;",
          "  vFireColor = aFireColor;",
          "  vFrozen = aFrozen;",
          "  vec3 p = position;",
          "  if (aFrozen < 0.5) {",
          "    float breath = 1.0 + 0.045 * sin(uTime * 2.4 + aPhase) * (1.0 - 0.5 * aPart);",
          "    float firePulse = 1.0 + aFire * 0.28 * (1.0 - 0.4 * aPart);",
          "    p *= breath * firePulse;",
          "  }",
          "  vec4 worldLocal = vec4(p, 1.0);",
          "  vec3 instNormal = normal;",
          "#ifdef USE_INSTANCING",
          "  worldLocal = instanceMatrix * worldLocal;",
          "  instNormal = mat3(instanceMatrix) * normal;",
          "#endif",
          "  vec4 mvPos = modelViewMatrix * worldLocal;",
          "  vNormalView = normalize(normalMatrix * instNormal);",
          "  vViewDir = normalize(-mvPos.xyz);",
          "  gl_Position = projectionMatrix * mvPos;",
          "}",
        ].join("\n"),
        fragmentShader: [
          "uniform float uSearchFocus;",
          "varying float vPart;",
          "varying vec3 vColor;",
          "varying float vFire;",
          "varying vec3 vFireColor;",
          "varying float vFrozen;",
          "varying vec3 vNormalView;",
          "varying vec3 vViewDir;",
          "void main() {",
          "  vec3 N = normalize(vNormalView);",
          "  vec3 V = normalize(vViewDir);",
          "  float ndotv = clamp(abs(dot(N, V)), 0.0, 1.0);",
          "  float fresnel = pow(1.0 - ndotv, 1.85);",
          "  float isFrozen = (uSearchFocus > 0.5 && vFrozen > 0.5) ? 1.0 : 0.0;",
          "  if (isFrozen > 0.5) {",
          "    vec3 slate = vec3(0.09, 0.14, 0.24) * (0.45 + 0.45 * ndotv + 0.3 * fresnel);",
          "    gl_FragColor = vec4(slate, 0.24);",
          "    return;",
          "  }",
          "  float somaCore = (1.0 - smoothstep(0.0, 0.32, vPart)) * pow(ndotv, 1.2);",
          "  float dendriteTip = smoothstep(0.65, 1.0, vPart);",
          "  vec3 baseCol = mix(vColor * 0.58, vColor * 1.18, clamp(fresnel * 1.1 + somaCore * 0.7, 0.0, 1.0));",
          "  baseCol += (vColor * 0.38 + vec3(0.14)) * somaCore;",
          "  baseCol += vColor * (0.30 * dendriteTip);",
          "  vec3 col = mix(baseCol, vFireColor * 1.35 + vec3(0.45) * somaCore, clamp(vFire, 0.0, 1.0));",
          "  float alpha = clamp(0.72 + 0.25 * fresnel + vFire * 0.28, 0.0, 1.0);",
          "  gl_FragColor = vec4(col, alpha);",
          "}",
        ].join("\n"),
        transparent: true,
        depthWrite: true,
      });
    },

    createHologramPersonMaterial: function (colorHex) {
      return new THREE.ShaderMaterial({
        uniforms: {
          uColor: { value: new THREE.Color(colorHex || "#38bdf8") },
          uActive: { value: 0.0 },
          uTime: { value: 0.0 },
        },
        vertexShader: [
          "varying vec3 vNormalView;",
          "varying vec3 vViewDir;",
          "varying vec3 vLocalPos;",
          "void main() {",
          "  vLocalPos = position;",
          "  vec4 mvPos = modelViewMatrix * vec4(position, 1.0);",
          "  vNormalView = normalize(normalMatrix * normal);",
          "  vViewDir = normalize(-mvPos.xyz);",
          "  gl_Position = projectionMatrix * mvPos;",
          "}",
        ].join("\n"),
        fragmentShader: [
          "uniform vec3 uColor;",
          "uniform float uActive;",
          "uniform float uTime;",
          "varying vec3 vNormalView;",
          "varying vec3 vViewDir;",
          "varying vec3 vLocalPos;",
          "void main() {",
          "  vec3 N = normalize(vNormalView);",
          "  vec3 V = normalize(vViewDir);",
          "  float ndotv = clamp(abs(dot(N, V)), 0.0, 1.0);",
          "  float rim = pow(1.0 - ndotv, 1.55);",
          "  float scan = 0.86 + 0.14 * sin(vLocalPos.y * 28.0 - uTime * 3.5);",
          "  float boost = 1.0 + uActive * 1.15;",
          "  vec3 col = mix(uColor * 0.52, vec3(0.92, 0.98, 1.0), rim * (0.45 + 0.4 * uActive)) * scan * boost;",
          "  float alpha = clamp((0.34 + rim * 0.58 + uActive * 0.28) * scan, 0.16, 0.96);",
          "  gl_FragColor = vec4(col, alpha);",
          "}",
        ].join("\n"),
        transparent: true,
        depthWrite: false,
        side: THREE.FrontSide,
      });
    },

    connectStream: function (baseUrl, onEvent, onReconnect) {
      if (!baseUrl) return null;
      var wsUrl = baseUrl.replace(/^http/, "ws") + "/v1/recall/stream";
      var ws = null;
      var closed = false;
      var hadOpen = false;
      function open() {
        if (closed) return;
        try {
          ws = new WebSocket(wsUrl);
          ws.onopen = function () {
            if (hadOpen && typeof onReconnect === "function") onReconnect();
            hadOpen = true;
          };
          ws.onmessage = function (ev) {
            try {
              var msg = JSON.parse(ev.data);
              onEvent(msg);
            } catch (e) {}
          };
          ws.onerror = function () {
            try { ws.close(); } catch (_) {}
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
