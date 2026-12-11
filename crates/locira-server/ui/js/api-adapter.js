/* Locira Living Brain HTTP + WebSocket API & offline demo fallback adapter. */
(function () {
  "use strict";
  var FG = (window.FG = window.FG || {});

  function getJSON(base, path) {
    return fetch(base + path, { headers: { Accept: "application/json" } }).then(function (r) {
      if (!r.ok) {
        return r.json().catch(function () { return { error: "HTTP " + r.status }; })
          .then(function (body) { throw new Error("GET " + path + " -> " + r.status + " " + (body.error || "")); });
      }
      return r.json();
    });
  }

  function makeDemoBrain() {
    var now = Math.floor(Date.now() / 1000);
    var day = 86400;
    var items = [
      { id: 1, uid: "demo-1", kind: "rule", brain_region: "pfc", title: "Prefer fast local CPU models", text: "Always run embeddings & reranking locally on host CPU before cloud fallback.", tier: "core", pinned: 1, ephemeral: 0, trust_score: 1.0, sensitivity: "normal", ts: now - 5 * day, last_accessed: now - 300 },
      { id: 2, uid: "demo-2", kind: "comet", brain_region: "pfc", title: "Locira v1 Release Milestone", text: "Upcoming deadline — brightening in Prefrontal Cortex.", tier: "active", pinned: 0, ephemeral: 1, event_time: now + 2 * day, expires_at: now + 8 * day, trust_score: 1.0, sensitivity: "normal", ts: now - 2 * day, last_accessed: now },
      { id: 3, uid: "demo-3", kind: "playbook", brain_region: "basal_ganglia", title: "Verify API schema before UI edit", text: "Trigger: editing frontend. Procedure: read backend JSON keys first. Avoid guessing keys.", tier: "core", pinned: 1, ephemeral: 0, trust_score: 0.96, lesson_stage: "graduated", success_count: 4, failure_count: 0, sensitivity: "normal", ts: now - 10 * day, last_accessed: now - 120 },
      { id: 4, uid: "demo-4", kind: "lesson", brain_region: "hippocampus", title: "Use WAL + RO pool for concurrent interns", text: "Probationary 2/3 lesson waiting for one more distinct session win.", tier: "active", pinned: 0, ephemeral: 0, trust_score: 0.81, lesson_stage: "probationary", success_count: 2, failure_count: 0, sensitivity: "normal", ts: now - 1 * day, last_accessed: now - 600 },
      { id: 5, uid: "demo-5", kind: "project_ref", brain_region: "neocortex", title: "Project Ref: UniverseViewer", text: "3D WebGL2 + Meta Quest WebXR renderer located at ~/Projects/UniverseViewer.", tier: "core", pinned: 1, ephemeral: 0, trust_score: 1.0, sensitivity: "normal", ts: now - 14 * day, last_accessed: now - 4000 },
      { id: 6, uid: "demo-6", kind: "image", brain_region: "occipital", title: "System Architecture Whiteboard", text: "Diagram showing Lead Researcher + 7 Specialist Interns fan-out.", tier: "active", pinned: 0, ephemeral: 0, trust_score: 1.0, sensitivity: "normal", ts: now - 3 * day, last_accessed: now - 900 },
      { id: 7, uid: "demo-7", kind: "audio", brain_region: "temporal", title: "Design Voice Memo", text: "Whisper transcript: focus on human-like memory and Mastery Gate.", tier: "active", pinned: 0, ephemeral: 0, trust_score: 1.0, sensitivity: "normal", ts: now - 2 * day, last_accessed: now - 1200 },
      { id: 8, uid: "demo-8", kind: "warning", brain_region: "amygdala", title: "Quarantined: Skip CSRF check", text: "Caused regression twice; quarantined in Amygdala.", tier: "decaying", pinned: 0, ephemeral: 0, trust_score: 0.24, lesson_stage: "demoted", success_count: 1, failure_count: 3, decay: 0.75, sensitivity: "normal", ts: now - 6 * day, last_accessed: now - 6 * day },
      { id: 9, uid: "demo-9", kind: "fact", origin: "self_researched", brain_region: "neocortex", title: "Hypothesis: White miso + lemon pan glaze", text: "Provisional self-researched pairing waiting for real-world tasting validation.", tier: "active", pinned: 0, ephemeral: 0, trust_score: 0.65, sensitivity: "normal", ts: now - 3600, last_accessed: now - 3600 },
    ];
    var edges = [
      { src: 1, dst: 3, strength: 0.92, rel: "supports" },
      { src: 3, dst: 5, strength: 0.88, rel: "references_project" },
      { src: 4, dst: 3, strength: 0.78, rel: "similar_to" },
      { src: 6, dst: 7, strength: 0.82, rel: "depicts" },
      { src: 8, dst: 3, strength: 0.65, rel: "contradicts" },
      { src: 9, dst: 5, strength: 0.74, rel: "supports" },
    ];
    return {
      source: "demo",
      baseUrl: "",
      items: items,
      totalItems: items.length,
      edges: edges,
      stats: { items: items.length, chunks: items.length, links: edges.length, topics: 4, by_tier: { hot: 3, warm: 4, cold: 1 }, by_region: {} },
    };
  }

  FG.api = {
    resolveBase: function () {
      var params = new URLSearchParams(window.location.search);
      if (params.get("demo")) return null;
      if (params.get("api")) return params.get("api").replace(/\/+$/, "");
      if (window.location.protocol.startsWith("http")) return window.location.origin;
      return "http://127.0.0.1:8777";
    },

    load: function (opts) {
      opts = opts || {};
      var base = FG.api.resolveBase();
      if (!base) return Promise.resolve(makeDemoBrain());
      var cap = Math.max(1, opts.cap || 3000);
      var priv = opts.includePrivate ? "1" : "0";
      var asOfQ = opts.asOf ? ("&as_of=" + encodeURIComponent(opts.asOf)) : "";

      return Promise.all([
        getJSON(base, "/v1/viewer/items?limit=" + cap + "&offset=0&include_private=" + priv + asOfQ),
        getJSON(base, "/v1/viewer/edges?min_strength=0.15&limit=5000"),
        getJSON(base, "/v1/viewer/stats"),
        getJSON(base, "/v1/viewer/regions"),
      ]).then(function (parts) {
        return {
          source: "live",
          baseUrl: base,
          items: parts[0].items || [],
          totalItems: parts[0].total || 0,
          edges: parts[1].edges || [],
          stats: parts[2] || {},
          regions: parts[3] || [],
        };
      }).catch(function (err) {
        console.warn("Locira API unreachable, falling back to demo:", err);
        var d = makeDemoBrain();
        d.source = "demo (offline)";
        return d;
      });
    },

    recall: function (base, query) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/recall", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ query: query, depth: "fast", token_budget: 1500, source_label: "brain_ui" }),
      }).then(function (r) { return r.ok ? r.json() : null; });
    },

    loadSettings: function (base) {
      if (!base) return Promise.resolve(null);
      return getJSON(base, "/v1/settings").catch(function () { return null; });
    },

    saveSettings: function (base, patch) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/settings", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(patch || {}),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    runSleep: function (base) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/sleep", { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}" })
        .then(function (r) { return r.ok ? r.json() : null; })
        .catch(function () { return null; });
    },

    testSleepModel: function (base, overrides) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/sleep/test", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(overrides || {}),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    fetchSleepModels: function (base, overrides) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/sleep/models", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(overrides || {}),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    reportOutcome: function (base, itemId, outcome) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/mcp", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          jsonrpc: "2.0", id: 1, method: "tools/call",
          params: { name: "locira_report_outcome", arguments: { item_id: itemId, outcome: outcome, session_id: "brain_ui" } },
        }),
      }).then(function (r) { return r.ok ? r.json() : null; });
    },

    listPokes: function (base) {
      if (!base) return Promise.resolve({ pokes: [] });
      return getJSON(base, "/v1/attention/pokes?scan=1&status=all&limit=40").catch(function () { return { pokes: [] }; });
    },

    resolvePoke: function (base, id, status, snoozeHours) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/attention/pokes/" + id + "/resolve", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ status: status, snooze_hours: snoozeHours || null, note: "Resolved via 3D HUD" }),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    dispatchPoke: function (base, id, dryRun) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/attention/dispatch", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ poke_id: id || null, dry_run: dryRun !== false }),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    listSim: function (base) {
      if (!base) return Promise.resolve({ problems: [] });
      return getJSON(base, "/v1/sim/problems?status=all&limit=40").catch(function () { return { problems: [] }; });
    },

    rsiStatus: function (base) {
      if (!base) return Promise.resolve(null);
      return getJSON(base, "/v1/rsi/status").catch(function () { return null; });
    },

    rsiTuneCpu: function (base, apply) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/rsi/tune-recall", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ apply: !!apply }),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    rsiRollback: function (base, runId) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/rsi/rollback/" + runId, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: "{}",
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    curiosityStatus: function (base) {
      if (!base) return Promise.resolve(null);
      return getJSON(base, "/v1/curiosity/status").catch(function () { return null; });
    },

    listDiscoveries: function (base) {
      if (!base) return Promise.resolve({ discoveries: [] });
      return getJSON(base, "/v1/curiosity/discoveries?limit=30").catch(function () { return { discoveries: [] }; });
    },

    seedCuriosity: function (base, question, topicPath) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/curiosity/seed", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ question: question, topic_path: topicPath || null }),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    discoveryFeedback: function (base, id, outcome, note) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/curiosity/discoveries/" + id + "/feedback", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ outcome: outcome, note: note || null, session_id: "brain_ui" }),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    getSelfProfile: function (base) {
      if (!base) return Promise.resolve(null);
      return getJSON(base, "/v1/self/profile").catch(function () { return null; });
    },

    pruneSelfTrait: function (base, id) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/self/traits/" + id, {
        method: "DELETE",
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },
  };
})();
