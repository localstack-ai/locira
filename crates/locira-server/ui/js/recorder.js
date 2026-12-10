/* Zero-dependency 60fps WebM canvas recorder & privacy Demo Mode helper for Locira 3D Brain. */
(function () {
  "use strict";
  var FG = (window.FG = window.FG || {});

  var mediaRecorder = null;
  var chunks = [];
  var autoStopTimer = null;

  FG.demoMode = false;

  FG.redactText = function (text) {
    if (!FG.demoMode || !text) return text;
    return String(text)
      .replace(/\/home\/[^\s"'`]+/g, "/home/<demo>")
      .replace(/\/Users\/[^\s"'`]+/g, "/Users/<demo>")
      .replace(/(?:sk|rk|pk)-[A-Za-z0-9_-]{12,}/g, "[REDACTED]");
  };

  function pickMime() {
    if (typeof MediaRecorder === "undefined") return "";
    var candidates = [
      "video/webm;codecs=vp9",
      "video/webm;codecs=vp8",
      "video/webm",
    ];
    for (var i = 0; i < candidates.length; i++) {
      if (MediaRecorder.isTypeSupported(candidates[i])) return candidates[i];
    }
    return "";
  }

  function downloadBlob(blob) {
    var url = URL.createObjectURL(blob);
    var a = document.createElement("a");
    var ts = new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19);
    a.href = url;
    a.download = "locira-brain-demo-" + ts + ".webm";
    document.body.appendChild(a);
    a.click();
    setTimeout(function () {
      document.body.removeChild(a);
      URL.revokeObjectURL(url);
    }, 300);
  }

  FG.recorder = {
    isRecording: function () {
      return !!(mediaRecorder && mediaRecorder.state === "recording");
    },

    toggle: function (canvas, maxSeconds, onStateChange) {
      if (FG.recorder.isRecording()) {
        FG.recorder.stop();
        return;
      }
      if (!canvas || typeof canvas.captureStream !== "function" || typeof MediaRecorder === "undefined") {
        if (onStateChange) onStateChange(false, "MediaRecorder not supported in this browser");
        return;
      }
      var mime = pickMime();
      var stream = canvas.captureStream(60);
      chunks = [];
      mediaRecorder = mime
        ? new MediaRecorder(stream, { mimeType: mime, videoBitsPerSecond: 6000000 })
        : new MediaRecorder(stream);

      mediaRecorder.ondataavailable = function (ev) {
        if (ev.data && ev.data.size > 0) chunks.push(ev.data);
      };
      mediaRecorder.onstop = function () {
        clearTimeout(autoStopTimer);
        var blob = new Blob(chunks, { type: mime || "video/webm" });
        if (blob.size > 0) downloadBlob(blob);
        chunks = [];
        if (onStateChange) onStateChange(false, "Saved WebM demo clip");
      };

      mediaRecorder.start(250);
      var limitMs = Math.max(3, maxSeconds || 15) * 1000;
      autoStopTimer = setTimeout(function () {
        FG.recorder.stop();
      }, limitMs);
      if (onStateChange) onStateChange(true, "Recording (" + Math.round(limitMs / 1000) + "s max)…");
    },

    stop: function () {
      clearTimeout(autoStopTimer);
      if (mediaRecorder && mediaRecorder.state === "recording") {
        mediaRecorder.stop();
      }
    },
  };
})();
