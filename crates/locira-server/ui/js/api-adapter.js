/* Locira Living Brain HTTP + WebSocket API & offline demo fallback adapter. */
(function () {
  "use strict";
  var FG = (window.FG = window.FG || {});

  var ACTIVE_BRAIN_KEY = "locira-active-brain";
  var ACTIVE_PROJECT_KEY = "locira-active-project";
  var ACTIVE_LAYERS_PREFIX = "locira-active-layers:";
  var VIEW_SCOPE_KEY = "locira-view-scope";
  var activeBrain = (function () {
    try {
      var p = new URLSearchParams(window.location.search).get("brain");
      if (p && p.trim()) return p.trim();
      var saved = localStorage.getItem(ACTIVE_BRAIN_KEY);
      if (saved && saved.trim()) return saved.trim();
    } catch (_) {}
    return "core";
  })();
  var activeProject = (function () {
    try {
      var p = new URLSearchParams(window.location.search).get("project");
      if (p && p.trim()) return p.trim();
      var saved = localStorage.getItem(ACTIVE_PROJECT_KEY);
      if (saved && saved.trim()) return saved.trim();
    } catch (_) {}
    return "";
  })();
  var activeLayers = [];
  var hasExplicitLayers = false;
  var hasPersistedLayers = false;
  function loadSavedLayersForBrain(brainId) {
    activeLayers = [];
    hasExplicitLayers = false;
    hasPersistedLayers = false;
    try {
      var raw = localStorage.getItem(ACTIVE_LAYERS_PREFIX + (brainId || "core"));
      if (raw !== null) {
        var parsed = JSON.parse(raw);
        if (Array.isArray(parsed)) {
          activeLayers = parsed.map(String).filter(function (s) { return !!s.trim(); });
          hasExplicitLayers = true;
          hasPersistedLayers = true;
          return;
        }
      }
      var qp = new URLSearchParams(window.location.search).get("layers");
      if (qp !== null) {
        activeLayers = (qp === "__none__") ? [] : qp.split(",").map(function (s) { return s.trim(); }).filter(Boolean);
        hasExplicitLayers = true;
        hasPersistedLayers = true;
      }
    } catch (_) {}
  }
  loadSavedLayersForBrain(activeBrain);
  var viewScope = (function () {
    try {
      var saved = localStorage.getItem(VIEW_SCOPE_KEY);
      if (saved === "project" || saved === "permanent" || saved === "all") return saved;
    } catch (_) {}
    return "all";
  })();

  function brainHeaders(extra) {
    var h = Object.assign({}, extra || {});
    if (activeBrain) h["X-Locira-Brain"] = activeBrain;
    if (hasExplicitLayers) {
      h["X-Locira-Layers"] = activeLayers.length ? activeLayers.join(",") : "__none__";
      var nonPerm = activeLayers.filter(function (x) { return x !== "permanent"; });
      if (nonPerm.length === 1) {
        h["X-Locira-Project"] = nonPerm[0];
      } else if (nonPerm.length === 0 && activeLayers.indexOf("permanent") !== -1) {
        h["X-Locira-Project"] = "permanent";
      }
    } else if (activeProject) {
      h["X-Locira-Project"] = (activeProject === "__permanent__") ? "permanent" : activeProject;
    }
    return h;
  }

  function getJSON(base, path, skipBrainHeader) {
    var headers = skipBrainHeader ? { Accept: "application/json" } : brainHeaders({ Accept: "application/json" });
    return fetch(base + path, { headers: headers }).then(function (r) {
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
      { id: 6, uid: "demo-6", kind: "image", brain_region: "occipital", title: "System Architecture Whiteboard", text: "Diagram showing Prefrontal Cortex + 7 Brain Regions fan-out.", tier: "active", pinned: 0, ephemeral: 0, trust_score: 1.0, sensitivity: "normal", ts: now - 3 * day, last_accessed: now - 900 },
      { id: 7, uid: "demo-7", kind: "audio", brain_region: "temporal", title: "Design Voice Memo", text: "Whisper transcript: focus on human-like memory and Mastery Gate.", tier: "active", pinned: 0, ephemeral: 0, trust_score: 1.0, sensitivity: "normal", ts: now - 2 * day, last_accessed: now - 1200 },
      { id: 8, uid: "demo-8", kind: "warning", brain_region: "amygdala", title: "Quarantined: Skip CSRF check", text: "Caused regression twice; quarantined in Amygdala.", tier: "decaying", pinned: 0, ephemeral: 0, trust_score: 0.24, lesson_stage: "demoted", success_count: 1, failure_count: 3, decay: 0.75, sensitivity: "normal", ts: now - 6 * day, last_accessed: now - 6 * day },
      { id: 9, uid: "demo-9", kind: "fact", origin: "self_researched", brain_region: "neocortex", title: "Hypothesis: White miso + lemon pan glaze", text: "Provisional self-researched pairing waiting for real-world tasting validation.", tier: "active", pinned: 0, ephemeral: 0, trust_score: 0.65, sensitivity: "normal", ts: now - 3600, last_accessed: now - 3600 },
      { id: 10, uid: "demo-10", kind: "video", brain_region: "occipital", title: "Neural Trace Flythrough Clip", text: "Recorded walkthrough of a whole-brain recall wave lighting up Occipital and Hippocampus lobes.", tier: "active", pinned: 0, ephemeral: 0, trust_score: 0.98, sensitivity: "normal", ts: now - 1800, last_accessed: now - 100 },
    ];
    var edges = [
      { src: 1, dst: 3, strength: 0.92, rel: "supports" },
      { src: 3, dst: 5, strength: 0.88, rel: "references_project" },
      { src: 4, dst: 3, strength: 0.78, rel: "similar_to" },
      { src: 6, dst: 7, strength: 0.82, rel: "depicts" },
      { src: 8, dst: 3, strength: 0.65, rel: "contradicts" },
      { src: 9, dst: 5, strength: 0.74, rel: "supports" },
      { src: 10, dst: 6, strength: 0.86, rel: "depicts" },
      { src: 10, dst: 4, strength: 0.79, rel: "supports" },
    ];
    return {
      source: "demo",
      baseUrl: "",
      items: items,
      totalItems: items.length,
      edges: edges,
      stats: { items: items.length, chunks: items.length, links: edges.length, topics: 4, by_tier: { hot: 3, warm: 5, cold: 1 }, by_region: {} },
    };
  }

  function makeDemoTraces() {
    var now = Math.floor(Date.now() / 1000);
    return [
      {
        recall_id: "demo-trace-multimodal",
        query: "system architecture diagram audio memo & flythrough",
        intent: "visual_media",
        source: "mcp",
        created_at: now - 180,
        total_ms: 4.6,
        item_count: 4,
        intern_hits: [
          { intern: "visual", color: "#2dd4bf", node_ids: [6, 10], t_offset_ms: 1 },
          { intern: "archivist", color: "#fb923c", node_ids: [7, 5, 6], t_offset_ms: 2 },
          { intern: "connector", color: "#34d399", node_ids: [10, 6, 7], t_offset_ms: 3 },
          { intern: "associator", color: "#a855f7", node_ids: [4, 7], t_offset_ms: 3 },
        ],
        spreading_edges: [[10, 6], [6, 7], [10, 4]],
        convergence_ids: [6, 7, 10],
        selected_ids: [6, 7, 10, 4],
        scores: {
          "6": { rerank: 0.94, vec_text: 0.88, bm25: 0.72, convergence: 0.25, final_score: 0.952 },
          "7": { rerank: 0.89, vec_text: 0.81, bm25: 0.69, convergence: 0.25, final_score: 0.914 },
          "10": { rerank: 0.91, vec_text: 0.84, bm25: 0.64, convergence: 0.25, final_score: 0.928 },
          "4": { rerank: 0.74, vec_text: 0.71, bm25: 0.45, convergence: 0.12, final_score: 0.761 },
        },
      },
      {
        recall_id: "demo-trace-playbook",
        query: "verify API schema and fast local CPU rules",
        intent: "how_to",
        source: "brain_ui",
        created_at: now - 620,
        total_ms: 2.8,
        item_count: 4,
        intern_hits: [
          { intern: "permanent", color: "#60a5fa", node_ids: [1, 3, 5], t_offset_ms: 1 },
          { intern: "connector", color: "#34d399", node_ids: [3, 5, 4], t_offset_ms: 2 },
          { intern: "auditor", color: "#f43f5e", node_ids: [1, 8], t_offset_ms: 2 },
        ],
        spreading_edges: [[1, 3], [3, 5], [4, 3]],
        convergence_ids: [1, 3, 5],
        selected_ids: [3, 1, 5, 4],
        scores: {
          "3": { rerank: 0.97, vec_text: 0.91, bm25: 0.84, convergence: 0.25, final_score: 0.968 },
          "1": { rerank: 0.92, vec_text: 0.85, bm25: 0.76, convergence: 0.25, final_score: 0.915 },
          "5": { rerank: 0.83, vec_text: 0.79, bm25: 0.58, convergence: 0.25, final_score: 0.842 },
          "4": { rerank: 0.76, vec_text: 0.74, bm25: 0.49, convergence: 0.0, final_score: 0.754 },
        },
      },
      {
        recall_id: "demo-trace-deadline",
        query: "Locira v1 release milestone & warnings",
        intent: "timeline_alert",
        source: "cli",
        created_at: now - 1400,
        total_ms: 3.1,
        item_count: 3,
        intern_hits: [
          { intern: "historian", color: "#facc15", node_ids: [2, 4], t_offset_ms: 1 },
          { intern: "auditor", color: "#f43f5e", node_ids: [8, 1], t_offset_ms: 2 },
        ],
        spreading_edges: [[8, 3], [4, 3]],
        convergence_ids: [2, 8],
        selected_ids: [2, 8, 1],
        scores: {
          "2": { rerank: 0.93, vec_text: 0.87, bm25: 0.80, convergence: 0.15, final_score: 0.921 },
          "8": { rerank: 0.81, vec_text: 0.65, bm25: 0.62, convergence: 0.10, final_score: 0.788 },
          "1": { rerank: 0.77, vec_text: 0.72, bm25: 0.51, convergence: 0.0, final_score: 0.742 },
        },
      },
      {
        recall_id: "demo-trace-curiosity",
        query: "provisional self-researched glaze & UniverseViewer",
        intent: "broad_recall",
        source: "curiosity",
        created_at: now - 3600,
        total_ms: 5.2,
        item_count: 3,
        intern_hits: [
          { intern: "associator", color: "#a855f7", node_ids: [9, 5], t_offset_ms: 2 },
          { intern: "visual", color: "#2dd4bf", node_ids: [6, 10], t_offset_ms: 3 },
        ],
        spreading_edges: [[9, 5], [10, 6]],
        convergence_ids: [5, 6],
        selected_ids: [9, 5, 6],
        scores: {
          "9": { rerank: 0.86, vec_text: 0.83, bm25: 0.71, convergence: 0.10, final_score: 0.855 },
          "5": { rerank: 0.82, vec_text: 0.78, bm25: 0.65, convergence: 0.10, final_score: 0.812 },
          "6": { rerank: 0.79, vec_text: 0.75, bm25: 0.54, convergence: 0.10, final_score: 0.782 },
        },
      },
    ];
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
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ query: query, depth: "fast", token_budget: 1500, source_label: "brain_ui" }),
      }).then(function (r) { return r.ok ? r.json() : null; });
    },

    getStats: function (base) {
      if (!base) return Promise.resolve(null);
      return getJSON(base, "/v1/viewer/stats").catch(function () { return null; });
    },

    loadTraces: function (base, limit) {
      if (!base) return Promise.resolve({ traces: makeDemoTraces() });
      var cap = Math.max(1, Math.min(200, limit || 50));
      return getJSON(base, "/v1/viewer/traces?limit=" + cap).catch(function () {
        return { traces: [] };
      });
    },

    loadSettings: function (base) {
      if (!base) return Promise.resolve(null);
      return getJSON(base, "/v1/settings").catch(function () { return null; });
    },

    saveSettings: function (base, patch) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/settings", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify(patch || {}),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    saveSettingsAsDefault: function (base, opts) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/settings/save-default", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify(opts || {}),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    resetSettingsDefaults: function (base, mode) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/settings/reset", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ mode: mode || "factory" }),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    exportBackup: function (base, viewerSettings) {
      if (!base) return Promise.resolve({ error: "Demo mode — start the live Locira server to export a backup." });
      return fetch(base + "/v1/backup/export", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ viewer_settings: viewerSettings || null }),
      }).then(function (r) {
        if (!r.ok) {
          return r.json().catch(function () { return { error: "HTTP " + r.status }; });
        }
        var fname = r.headers.get("X-Locira-Backup-Filename") || "locira-backup.tar.gz";
        var disp = r.headers.get("Content-Disposition") || "";
        var m = disp.match(/filename="([^"]+)"/);
        if (m && m[1]) fname = m[1];
        return r.blob().then(function (blob) { return { blob: blob, filename: fname }; });
      }).catch(function (err) { return { error: String(err) }; });
    },

    restoreBackup: function (base, file) {
      if (!base) return Promise.resolve({ error: "Demo mode — start the live Locira server to restore a backup." });
      return fetch(base + "/v1/backup/restore", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/gzip" }),
        body: file,
      }).then(function (r) {
        return r.json().catch(function () { return { error: "HTTP " + r.status }; }).then(function (body) {
          if (!r.ok && (!body || !body.error)) return { error: "HTTP " + r.status };
          return body;
        });
      }).catch(function (err) { return { error: String(err) }; });
    },

    runSleep: function (base) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/sleep", { method: "POST", headers: brainHeaders({ "Content-Type": "application/json" }), body: "{}" })
        .then(function (r) { return r.json().catch(function () { return null; }); })
        .catch(function (err) { return { ok: false, error: String(err) }; });
    },

    sleepProject: function (base, uid) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/projects/" + encodeURIComponent(uid) + "/sleep", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: "{}",
      }).then(function (r) { return r.json(); }).catch(function (err) { return { error: String(err) }; });
    },

    sleepAllProjects: function (base) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/projects/sleep-all", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: "{}",
      }).then(function (r) { return r.json(); }).catch(function (err) { return { error: String(err) }; });
    },

    getSleepLog: function (base) {
      if (!base) return Promise.resolve(null);
      return getJSON(base, "/v1/sleep/log", true).catch(function () { return null; });
    },

    getPokeLog: function (base, id) {
      if (!base) return Promise.resolve(null);
      return getJSON(base, "/v1/attention/pokes/" + encodeURIComponent(id) + "/log").catch(function () { return null; });
    },

    testSleepModel: function (base, overrides) {
      if (!base) return Promise.resolve({ ok: false, error: "Demo mode — live server required" });
      return fetch(base + "/v1/sleep/test", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify(overrides || {}),
      })
        .then(function (r) {
          return r.json().catch(function () { return { ok: false, error: "HTTP " + r.status }; });
        })
        .catch(function (err) { return { ok: false, error: String(err) }; });
    },

    fetchSleepModels: function (base, overrides) {
      if (!base) return Promise.resolve({ ok: false, models: [], error: "Demo mode — live server required" });
      return fetch(base + "/v1/sleep/models", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify(overrides || {}),
      })
        .then(function (r) {
          return r.json().catch(function () { return { ok: false, models: [], error: "HTTP " + r.status }; });
        })
        .catch(function (err) { return { ok: false, models: [], error: String(err) }; });
    },

    discoverLocalModels: function (base, extraEndpoints) {
      if (!base) return Promise.resolve({ ok: false, scanned_count: 0, elapsed_ms: 0, endpoints: [], error: "Demo mode — live server required" });
      return fetch(base + "/v1/models/discover", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ extra_endpoints: Array.isArray(extraEndpoints) ? extraEndpoints : [] }),
      })
        .then(function (r) {
          return r.json().catch(function () { return { ok: false, endpoints: [], error: "HTTP " + r.status }; });
        })
        .catch(function (err) { return { ok: false, endpoints: [], error: String(err) }; });
    },

    probeModelEndpoint: function (base, payload) {
      if (!base) return Promise.resolve({ ok: false, models: [], error: "Demo mode — live server required" });
      return fetch(base + "/v1/models/probe", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify(payload || {}),
      })
        .then(function (r) {
          return r.json().catch(function () { return { ok: false, models: [], error: "HTTP " + r.status }; });
        })
        .catch(function (err) { return { ok: false, models: [], error: String(err) }; });
    },

    testModel: function (base, payload) {
      if (!base) return Promise.resolve({ ok: false, error: "Demo mode — live server required" });
      return fetch(base + "/v1/models/test", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify(payload || {}),
      })
        .then(function (r) {
          return r.json().catch(function () { return { ok: false, error: "HTTP " + r.status }; });
        })
        .catch(function (err) { return { ok: false, error: String(err) }; });
    },

    deleteMemory: function (base, idOrUid, opts) {
      if (!base) return Promise.resolve({ ok: false, error: "Demo mode" });
      opts = opts || {};
      var q = new URLSearchParams();
      if (opts.hard) q.set("hard", "true");
      if (opts.permanent === true) q.set("permanent", "true");
      else if (opts.permanent === false) q.set("permanent", "false");
      var qs = q.toString();
      return fetch(base + "/v1/memory/" + encodeURIComponent(String(idOrUid)) + (qs ? ("?" + qs) : ""), {
        method: "DELETE",
        headers: brainHeaders(),
      })
        .then(function (r) {
          return r.json().catch(function () { return { ok: false, error: "HTTP " + r.status }; }).then(function (body) {
            if (!r.ok) return Object.assign({ ok: false, error: "HTTP " + r.status }, body || {});
            return body;
          });
        })
        .catch(function (err) { return { ok: false, error: String(err) }; });
    },

    restoreMemory: function (base, idOrUid, opts) {
      if (!base) return Promise.resolve({ ok: false, error: "Demo mode" });
      opts = opts || {};
      var q = new URLSearchParams();
      if (opts.permanent === true) q.set("permanent", "true");
      else if (opts.permanent === false) q.set("permanent", "false");
      var qs = q.toString();
      return fetch(base + "/v1/memory/" + encodeURIComponent(String(idOrUid)) + "/restore" + (qs ? ("?" + qs) : ""), {
        method: "POST",
        headers: brainHeaders(),
      })
        .then(function (r) {
          return r.json().catch(function () { return { ok: false, error: "HTTP " + r.status }; }).then(function (body) {
            if (!r.ok) return Object.assign({ ok: false, error: "HTTP " + r.status }, body || {});
            return body;
          });
        })
        .catch(function (err) { return { ok: false, error: String(err) }; });
    },

    reportOutcome: function (base, itemId, outcome) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/mcp", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({
          jsonrpc: "2.0", id: 1, method: "tools/call",
          params: { name: "locira_report_outcome", arguments: { item_id: itemId, outcome: outcome, session_id: "brain_ui" } },
        }),
      }).then(function (r) { return r.ok ? r.json() : null; });
    },

    listPokes: function (base) {
      if (!base) return Promise.resolve({ pokes: [] });
      return getJSON(base, "/v1/attention/pokes?scan=1&status=active&limit=50").catch(function () { return { pokes: [] }; });
    },

    clearPokes: function (base) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/attention/clear", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: "{}",
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    resolvePoke: function (base, id, status, snoozeHours) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/attention/pokes/" + id + "/resolve", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ status: status, snooze_hours: snoozeHours || null, note: "Resolved via 3D HUD" }),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    dispatchPoke: function (base, id, dryRun) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/attention/dispatch", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ id: id || null, dry_run: dryRun !== false }),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    testAttention: function (base, mode) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/attention/test", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ mode: mode || "dry_run" }),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    attentionStatus: function (base) {
      if (!base) return Promise.resolve(null);
      return getJSON(base, "/v1/attention/status").catch(function () { return null; });
    },

    processAttentionQueue: function (base, opts) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/attention/process", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify(opts || {}),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    openHermesDesktop: function (base) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/attention/open-desktop", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: "{}",
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    listHarnesses: function (base) {
      if (!base) return Promise.resolve(null);
      return getJSON(base, "/v1/harnesses").catch(function () { return null; });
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
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ apply: !!apply }),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    rsiRollback: function (base, runId) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/rsi/rollback/" + runId, {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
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
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ question: question, topic_path: topicPath || null }),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    runCuriosity: function (base, opts) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/curiosity/run", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify(opts || {}),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    discoveryFeedback: function (base, id, outcome, note) {
      if (!base) return Promise.resolve(null);
      return fetch(base + "/v1/curiosity/discoveries/" + id + "/feedback", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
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
        headers: brainHeaders(),
      }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    },

    getActiveBrain: function () {
      return activeBrain;
    },

    setActiveBrain: function (id) {
      activeBrain = (id && String(id).trim()) || "core";
      try { localStorage.setItem(ACTIVE_BRAIN_KEY, activeBrain); } catch (_) {}
      loadSavedLayersForBrain(activeBrain);
      return activeBrain;
    },

    listBrains: function (base) {
      if (!base) return Promise.resolve(null);
      return getJSON(base, "/v1/brains", true).catch(function () { return null; });
    },

    createBrain: function (base, payload) {
      if (!base) return Promise.resolve({ error: "Demo mode" });
      return fetch(base + "/v1/brains", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload || {}),
      }).then(function (r) { return r.json(); }).catch(function (err) { return { error: String(err) }; });
    },

    assignBrain: function (base, id, payload) {
      if (!base) return Promise.resolve({ error: "Demo mode" });
      return fetch(base + "/v1/brains/" + encodeURIComponent(id) + "/assign", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload || {}),
      }).then(function (r) { return r.json(); }).catch(function (err) { return { error: String(err) }; });
    },

    unregisterBrain: function (base, id) {
      return this.deleteBrain(base, id, false);
    },

    deleteBrain: function (base, id, deleteFiles) {
      if (!base) return Promise.resolve({ error: "Demo mode" });
      var q = deleteFiles ? "?delete_files=true" : "";
      return fetch(base + "/v1/brains/" + encodeURIComponent(id) + q, {
        method: "DELETE",
      }).then(function (r) { return r.json(); }).catch(function (err) { return { error: String(err) }; });
    },

    setBrainActive: function (base, id, active) {
      if (!base) return Promise.resolve({ error: "Demo mode" });
      return fetch(base + "/v1/brains/" + encodeURIComponent(id) + "/active", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ active: !!active }),
      }).then(function (r) { return r.json(); }).catch(function (err) { return { error: String(err) }; });
    },

    setActiveBrains: function (base, ids) {
      if (!base) return Promise.resolve({ error: "Demo mode" });
      return fetch(base + "/v1/brains/active", {
        method: "PUT",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ active_brains: ids || [] }),
      }).then(function (r) { return r.json(); }).catch(function (err) { return { error: String(err) }; });
    },

    setBrainGuard: function (base, id, payload) {
      if (!base) return Promise.resolve({ error: "Demo mode" });
      return fetch(base + "/v1/brains/" + encodeURIComponent(id) + "/guard", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload || {}),
      }).then(function (r) { return r.json(); }).catch(function (err) { return { error: String(err) }; });
    },

    scanBrainNoise: function (base, id, dryRun) {
      if (!base) return Promise.resolve({ error: "Demo mode" });
      return fetch(base + "/v1/brains/" + encodeURIComponent(id) + "/scan-noise", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ dry_run: dryRun !== false }),
      }).then(function (r) { return r.json(); }).catch(function (err) { return { error: String(err) }; });
    },

    mergeBrains: function (base, payload) {
      if (!base) return Promise.resolve({ error: "Demo mode" });
      return fetch(base + "/v1/brains/merge", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload || {}),
      }).then(function (r) { return r.json(); }).catch(function (err) { return { error: String(err) }; });
    },

    getActiveLayers: function () {
      return activeLayers.slice();
    },

    hasSavedLayers: function () {
      return hasExplicitLayers;
    },

    hasUserPinnedLayers: function () {
      return hasPersistedLayers;
    },

    setActiveLayers: function (arr, opts) {
      var list = Array.isArray(arr) ? arr.map(String).filter(function (s) { return !!s.trim(); }) : [];
      var dedup = [];
      list.forEach(function (item) {
        if (dedup.indexOf(item) === -1) dedup.push(item);
      });
      activeLayers = dedup;
      hasExplicitLayers = true;
      var nonPerm = activeLayers.filter(function (x) { return x !== "permanent"; });
      if (nonPerm.length === 1) {
        activeProject = nonPerm[0];
      } else if (nonPerm.length === 0 && activeLayers.indexOf("permanent") !== -1) {
        activeProject = "__permanent__";
      } else {
        activeProject = "";
      }
      if (!opts || !opts.transient) {
        hasPersistedLayers = true;
        try {
          localStorage.setItem(ACTIVE_LAYERS_PREFIX + (activeBrain || "core"), JSON.stringify(activeLayers));
          localStorage.setItem(ACTIVE_PROJECT_KEY, activeProject);
        } catch (_) {}
      }
      return activeLayers.slice();
    },

    getActiveProject: function () {
      return activeProject;
    },

    setActiveProject: function (uid) {
      activeProject = (uid && String(uid).trim()) || "";
      try { localStorage.setItem(ACTIVE_PROJECT_KEY, activeProject); } catch (_) {}
      return activeProject;
    },

    getViewScope: function () {
      return viewScope;
    },

    setViewScope: function (scope) {
      viewScope = (scope === "project" || scope === "permanent") ? scope : "all";
      try { localStorage.setItem(VIEW_SCOPE_KEY, viewScope); } catch (_) {}
      return viewScope;
    },

    listProjects: function (base) {
      if (!base) return Promise.resolve(null);
      var h = { Accept: "application/json" };
      if (activeBrain) h["X-Locira-Brain"] = activeBrain;
      return fetch(base + "/v1/projects", { headers: h })
        .then(function (r) { return r.ok ? r.json() : null; })
        .catch(function () { return null; });
    },

    registerProject: function (base, payload) {
      if (!base) return Promise.resolve({ error: "Demo mode" });
      var h = { "Content-Type": "application/json" };
      if (activeBrain) h["X-Locira-Brain"] = activeBrain;
      return fetch(base + "/v1/projects", {
        method: "POST",
        headers: h,
        body: JSON.stringify(payload || {}),
      }).then(function (r) { return r.json(); }).catch(function (err) { return { error: String(err) }; });
    },

    unregisterProject: function (base, uid) {
      if (!base) return Promise.resolve({ error: "Demo mode" });
      var h = {};
      if (activeBrain) h["X-Locira-Brain"] = activeBrain;
      return fetch(base + "/v1/projects/" + encodeURIComponent(uid), {
        method: "DELETE",
        headers: h,
      }).then(function (r) { return r.json(); }).catch(function (err) { return { error: String(err) }; });
    },

    exportPack: function (base, opts) {
      if (!base) return Promise.resolve({ error: "Demo mode" });
      opts = opts || {};
      var q = new URLSearchParams();
      if (opts.name) q.set("name", opts.name);
      if (opts.tags) q.set("tags", opts.tags);
      if (opts.summary) q.set("summary", opts.summary);
      if (opts.topic) q.set("topic", opts.topic);
      if (opts.graduatedOnly) q.set("graduated_only", "true");
      var qs = q.toString();
      var url = base + "/v1/pack/export" + (qs ? ("?" + qs) : "");
      return fetch(url, { headers: brainHeaders() })
        .then(function (r) {
          if (!r.ok) {
            return r.json().catch(function () { return { error: "HTTP " + r.status }; })
              .then(function (b) { throw new Error(b.error || ("HTTP " + r.status)); });
          }
          var cd = r.headers.get("content-disposition") || "";
          var m = cd.match(/filename="([^"]+)"/);
          var filename = (m && m[1]) || ((opts.name || activeBrain || "locira-pack") + ".ctxpack");
          return r.blob().then(function (blob) { return { ok: true, blob: blob, filename: filename }; });
        })
        .catch(function (err) { return { error: String(err) }; });
    },

    importPackSource: function (base, payload) {
      if (!base) return Promise.resolve({ error: "Demo mode" });
      return fetch(base + "/v1/pack/import", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify(payload || {}),
      }).then(function (r) { return r.json(); }).catch(function (err) { return { error: String(err) }; });
    },

    importPackUpload: function (base, file, opts) {
      if (!base) return Promise.resolve({ error: "Demo mode" });
      opts = opts || {};
      var q = new URLSearchParams();
      if (opts.mode) q.set("mode", opts.mode);
      if (opts.name) q.set("name", opts.name);
      if (opts.tags) q.set("tags", opts.tags);
      if (opts.summary) q.set("summary", opts.summary);
      if (opts.trustPack) q.set("trust_pack", "true");
      var qs = q.toString();
      return fetch(base + "/v1/pack/import" + (qs ? ("?" + qs) : ""), {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/octet-stream" }),
        body: file,
      }).then(function (r) { return r.json(); }).catch(function (err) { return { error: String(err) }; });
    },

    trainerStatus: function (base) {
      if (!base) return Promise.resolve({ ok: false, available: false, topics: [], trainers: [] });
      return fetch(base + "/v1/trainer/status", { headers: brainHeaders({ Accept: "application/json" }), cache: "no-store" })
        .then(function (r) { return r.json(); })
        .catch(function (err) { return { ok: false, error: String(err), topics: [], trainers: [] }; });
    },

    trainerStart: function (base, payload) {
      if (!base) return Promise.resolve({ ok: false, error: "Demo mode" });
      return fetch(base + "/v1/trainer/start", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify(payload || {}),
      }).then(function (r) { return r.json(); }).catch(function (err) { return { ok: false, error: String(err) }; });
    },

    trainerStop: function (base, topic) {
      if (!base) return Promise.resolve({ ok: false, error: "Demo mode" });
      return fetch(base + "/v1/trainer/stop", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ topic: topic || null }),
      }).then(function (r) { return r.json(); }).catch(function (err) { return { ok: false, error: String(err) }; });
    },

    trainerLog: function (base, topic, lines) {
      if (!base) return Promise.resolve({ ok: false, running: false, log: "" });
      var q = new URLSearchParams();
      if (topic) q.set("topic", topic);
      if (lines) q.set("lines", String(lines));
      return fetch(base + "/v1/trainer/log?" + q.toString(), {
        headers: brainHeaders({ Accept: "application/json" }),
        cache: "no-store",
      }).then(function (r) { return r.json(); }).catch(function (err) { return { ok: false, running: false, error: String(err), log: "" }; });
    },

    trainerFetchModels: function (base, endpoint) {
      if (!base) return Promise.resolve({ ok: false, models: [], error: "Demo mode" });
      return fetch(base + "/v1/trainer/models", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ endpoint: endpoint || "" }),
      }).then(function (r) { return r.json(); }).catch(function (err) { return { ok: false, models: [], error: String(err) }; });
    },

    trainerGetDefaults: function (base) {
      if (!base) return Promise.resolve({ ok: false, has_saved_defaults: false, defaults: null });
      return fetch(base + "/v1/trainer/defaults", {
        headers: brainHeaders({ Accept: "application/json" }),
        cache: "no-store",
      }).then(function (r) { return r.json(); }).catch(function (err) { return { ok: false, error: String(err) }; });
    },

    trainerSaveDefaults: function (base, payload) {
      if (!base) return Promise.resolve({ ok: false, error: "Demo mode" });
      return fetch(base + "/v1/trainer/defaults", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify(payload || {}),
      }).then(function (r) { return r.json(); }).catch(function (err) { return { ok: false, error: String(err) }; });
    },

    trainerResetDefaults: function (base) {
      if (!base) return Promise.resolve({ ok: false, error: "Demo mode" });
      return fetch(base + "/v1/trainer/defaults", {
        method: "DELETE",
        headers: brainHeaders({ Accept: "application/json" }),
      }).then(function (r) { return r.json(); }).catch(function (err) { return { ok: false, error: String(err) }; });
    },

    trainerPlug: function (base, payload) {
      if (!base) return Promise.resolve({ ok: false, error: "Demo mode" });
      return fetch(base + "/v1/trainer/plug", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify(payload || {}),
      }).then(function (r) { return r.json(); }).catch(function (err) { return { ok: false, error: String(err) }; });
    },

    trainerImportBrain: function (base, payload) {
      if (!base) return Promise.resolve({ ok: false, error: "Demo mode" });
      return fetch(base + "/v1/trainer/import-brain", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify(payload || {}),
      }).then(function (r) { return r.json(); }).catch(function (err) { return { ok: false, error: String(err) }; });
    },

    renameBrain: function (base, id, name, description) {
      if (!base) return Promise.resolve({ ok: false, error: "Demo mode" });
      return fetch(base + "/v1/brains/" + encodeURIComponent(id) + "/rename", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ name: name, description: description }),
      }).then(function (r) { return r.json(); }).catch(function (err) { return { ok: false, error: String(err) }; });
    },

    renameProject: function (base, uid, name) {
      if (!base) return Promise.resolve({ ok: false, error: "Demo mode" });
      return fetch(base + "/v1/projects/" + encodeURIComponent(uid) + "/rename", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ name: name }),
      }).then(function (r) { return r.json(); }).catch(function (err) { return { ok: false, error: String(err) }; });
    },

    dreamRuns: function (base) {
      if (!base) return Promise.resolve({ runs: [] });
      return fetch(base + "/v1/dream/runs", { headers: brainHeaders() })
        .then(function (r) { return r.json(); })
        .catch(function () { return { runs: [] }; });
    },

    dreamProposals: function (base, status) {
      if (!base) return Promise.resolve({ proposals: [] });
      var q = status ? ("?status=" + encodeURIComponent(status)) : "";
      return fetch(base + "/v1/dream/proposals" + q, { headers: brainHeaders() })
        .then(function (r) { return r.json(); })
        .catch(function () { return { proposals: [] }; });
    },

    dreamApprove: function (base, id) {
      return fetch(base + "/v1/dream/proposals/" + encodeURIComponent(id) + "/approve", {
        method: "POST",
        headers: brainHeaders(),
      }).then(function (r) { return r.json(); });
    },

    dreamReject: function (base, id) {
      return fetch(base + "/v1/dream/proposals/" + encodeURIComponent(id) + "/reject", {
        method: "POST",
        headers: brainHeaders(),
      }).then(function (r) { return r.json(); });
    },

    dreamRejectAll: function (base, kind) {
      return fetch(base + "/v1/dream/proposals/reject-all", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify(kind ? { kind: kind } : {}),
      }).then(function (r) { return r.json(); });
    },

    dreamApplyPatch: function (base, id) {
      return fetch(base + "/v1/dream/proposals/" + encodeURIComponent(id) + "/apply-patch", {
        method: "POST",
        headers: brainHeaders(),
      }).then(function (r) { return r.json(); });
    },

    dreamRollback: function (base, runId, target) {
      return fetch(base + "/v1/dream/runs/" + encodeURIComponent(runId) + "/rollback", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ target: target || "project" }),
      }).then(function (r) { return r.json(); });
    },

    dreamAuditCollisions: function (base) {
      if (!base) return Promise.resolve({ error: "Demo mode" });
      return fetch(base + "/v1/dream/audit-collisions", {
        method: "POST",
        headers: brainHeaders(),
      }).then(function (r) { return r.json(); });
    },

    dreamAuditActiveBrains: function (base) {
      if (!base) return Promise.resolve({ error: "Demo mode" });
      return fetch(base + "/v1/dream/audit-collisions?scope=active_brains", {
        method: "POST",
        headers: brainHeaders(),
      }).then(function (r) { return r.json(); });
    },

    dreamRunActive: function (base) {
      if (!base) return Promise.resolve({ ok: false, error: "Demo mode" });
      return fetch(base + "/v1/dream/run-active", {
        method: "POST",
        headers: brainHeaders({ "Content-Type": "application/json" }),
        body: "{}",
      }).then(function (r) { return r.json(); }).catch(function (err) { return { ok: false, error: String(err) }; });
    },
  };
})();
