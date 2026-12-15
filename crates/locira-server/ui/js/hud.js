/* HUD wiring for Locira 3D Living Brain Visualizer, Live Firing & Mastery Tuner. */
(function () {
  "use strict";
  var FG = (window.FG = window.FG || {});
  var $ = function (id) { return document.getElementById(id); };

  var idleResetTimer = null;
  function scheduleIdleStatusReset(ms) {
    if (idleResetTimer) clearTimeout(idleResetTimer);
    idleResetTimer = setTimeout(function () {
      idleResetTimer = null;
      if (state.retrace && state.retrace.isPlaying && state.retrace.isPlaying()) return;
      setFiringStatus("Brain Idle", "idle");
      if ($("btnClearFocus")) $("btnClearFocus").classList.add("hidden");
    }, ms || 5000);
  }

  function setFiringStatus(text, tone) {
    var msg = text != null ? String(text) : "Brain Idle";
    if ($("firingStatus")) $("firingStatus").textContent = msg;
    var pill = $("firingStatusPill");
    if (!pill) return;
    if (!tone) {
      var low = msg.toLowerCase();
      if (low === "brain idle" || low.indexOf("ready") === 0) tone = "idle";
      else if (low.indexOf("frozen") === 0 || low.indexOf("attention") >= 0) tone = "frozen";
      else if (low.indexOf("sleep") >= 0) tone = "sleep";
      else if (low.indexOf("curiosity") >= 0 || low.indexOf("discovery") >= 0) tone = "curiosity";
      else tone = "active";
    }
    pill.classList.remove("is-idle", "is-active", "is-frozen", "is-curiosity", "is-sleep");
    pill.classList.add("is-" + tone);
    pill.setAttribute(
      "data-tip",
      "Live Brain Firing State|" + msg + "|tip:Shows real-time recall waves, Retrace playback, Curiosity cycles, and Sleep Consolidation status."
    );
  }

  var SETTINGS_KEY = "locira-brain-settings";
  var TRAINER_FORM_KEY = "locira-trainer-form-v4";
  var RESEARCH_PROFILE_PRESETS = {
    exact: { temperature: "0.15", topP: "0.85", topK: "20", sleepTemperature: "0.10", curiosityDepth: "practical" },
    balanced: { temperature: "0.35", topP: "0.90", topK: "40", sleepTemperature: "0.15", curiosityDepth: "practical" },
    creative: { temperature: "0.70", topP: "0.95", topK: "60", sleepTemperature: "0.25", curiosityDepth: "deep" },
    frontier: { temperature: "0.90", topP: "0.95", topK: "80", sleepTemperature: "0.35", curiosityDepth: "unlimited" },
  };
  var QUESTION_STOPWORDS = {
    what: 1, why: 1, how: 1, when: 1, where: 1, who: 1, which: 1, does: 1, do: 1, did: 1,
    is: 1, are: 1, was: 1, were: 1, be: 1, been: 1, being: 1, can: 1, could: 1, should: 1,
    would: 1, will: 1, may: 1, might: 1, the: 1, a: 1, an: 1, of: 1, in: 1, on: 1, at: 1,
    to: 1, for: 1, from: 1, by: 1, with: 1, about: 1, into: 1, through: 1, over: 1,
    between: 1, and: 1, or: 1, but: 1, if: 1, as: 1, that: 1, this: 1, these: 1, those: 1,
    it: 1, its: 1, we: 1, our: 1, us: 1, you: 1, your: 1, they: 1, their: 1, work: 1,
    works: 1, really: 1, actually: 1,
  };
  function slugifyQuestionJs(q) {
    var raw = String(q || "").trim().toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);
    if (!raw.length) return "";
    var meaningful = raw.filter(function (t) { return t.length >= 2 && !QUESTION_STOPWORDS[t]; });
    var chosen = (meaningful.length ? meaningful : raw).slice(0, 5);
    var out = "";
    for (var i = 0; i < chosen.length; i++) {
      var cand = out ? (out + "-" + chosen[i]) : chosen[i];
      if (cand.length <= 36) out = cand; else break;
    }
    if (!out) out = chosen[0].slice(0, 36);
    return out.replace(/^[-_]+|[-_]+$/g, "");
  }
  var SLEEP_PRESETS = {
    switchgear: { base: "http://127.0.0.1:8899/v1", model: "qwen4", models: ["qwen4", "inkling2-mini", "qwen3.8-iqr4", "qwen3-coder-next", "gpt-oss-20b"] },
    openai_compatible: { base: "http://127.0.0.1:11434/v1", model: "qwen4", models: ["qwen4", "qwen2.5:7b", "llama3.2:3b"] },
    openai: { base: "https://api.openai.com/v1", model: "gpt-4o-mini", models: ["gpt-4o-mini", "gpt-4.1-mini", "gpt-4.1-nano"] },
    anthropic: { base: "https://api.anthropic.com", model: "claude-3-5-haiku-latest", models: ["claude-3-5-haiku-latest", "claude-sonnet-4-20250514", "claude-3-7-sonnet-latest"] },
    gemini: { base: "https://generativelanguage.googleapis.com", model: "gemini-2.5-flash", models: ["gemini-2.5-flash", "gemini-2.5-pro", "gemini-2.0-flash"] },
    openrouter: { base: "https://openrouter.ai/api/v1", model: "qwen/qwen-2.5-72b-instruct", models: ["qwen/qwen-2.5-72b-instruct", "openai/gpt-4o-mini", "anthropic/claude-3.5-haiku"] },
    cpu_default: { base: "", model: "cpu_default", models: ["cpu_default"] },
  };
  var state = {
    brain: null,
    retrace: null,
    data: null,
    filters: { region: "all", type: "all", priv: false, asOf: null },
    opsTab: "pokes",
    opsPollTimer: null,
    expandedPokeLogs: {},
    pokeLogTimer: null,
    sleepLogTimer: null,
    trainerLogTimer: null,
    trainerModels: [],
    trainerForm: Object.assign({
      topic: "food",
      customTopic: "",
      question: "",
      model: "Qwen4-35B-A3B-Unbound",
      endpoint: "http://127.0.0.1:8000/v1",
      reasoning: "max",
      researchProfile: "auto",
      curiosityDepth: "auto",
      temperature: "",
      topP: "",
      topK: "",
      sleepTemperature: "",
      studyMinutes: 10,
      maxTurns: 40,
      cooldownSecs: 15,
      maxCycles: 0,
      schedule: "",
      plugMode: "sub-brain",
      autoPlug: false,
    }, (function () {
      try { return JSON.parse(localStorage.getItem(TRAINER_FORM_KEY) || "{}"); } catch (_) { return {}; }
    })()),
    logModalTimer: null,
    logModalOpts: null,
    logModalFontSize: 13,
    settingsTab: "viewer",
    helpTab: "overview",
    recalls: [],
    traces: [],
    activeTraceId: null,
    liveTraceBuf: {},
    playbackSpeed: 1.0,
    brains: [],
    projects: [],
    permanentCounts: { items: 0, links: 0 },
    activeStartupProject: null,
    hermesProfiles: [],
    harnessesData: null,
    savedHermesProfile: "",
    editingBrainId: null,
    refreshDebounceTimer: null,
    pendingBrainRefresh: false,
    pendingBrainRefreshEv: null,
    liveSyncTimer: null,
    settings: Object.assign({
      autoRotate: true,
      rotateSpeed: 0.08,
      showLabels: true,
      showTeam: true,
      showEdges: true,
      showCortex: true,
      defRideSpeed: 0.5,
      defRideCam: "ride",
      defRideLines: true,
      defRideLoop: false,
      defDemoRedact: false,
    }, JSON.parse(localStorage.getItem(SETTINGS_KEY) || "{}")),
  };

  function saveSettingsLocal() {
    localStorage.setItem(SETTINGS_KEY, JSON.stringify(state.settings));
    if (state.brain) state.brain.setSettings(state.settings);
  }

  function populateHermesProfileSelect(selectedVal) {
    var sel = $("setAttHermesProfile");
    if (!sel) return;
    var cur = selectedVal != null ? String(selectedVal) : sel.value;
    sel.innerHTML = "";
    var profiles = state.hermesProfiles || [];
    var defEntry = null;
    profiles.forEach(function (p) {
      if (p && p.name === "default") defEntry = p;
    });
    var defOpt = document.createElement("option");
    defOpt.value = "";
    defOpt.textContent = (defEntry && defEntry.display_name)
      ? (defEntry.display_name + " (Default — ~/.hermes)")
      : "Default (~/.hermes)";
    sel.appendChild(defOpt);
    var seen = { "": true, "default": true };
    profiles.forEach(function (p) {
      if (!p || !p.name || seen[p.name]) return;
      seen[p.name] = true;
      var opt = document.createElement("option");
      opt.value = p.name;
      var label = p.display_name ? (p.display_name + " (" + p.name + ")") : p.name;
      opt.textContent = label + (p.assigned_brain_id ? (" · " + p.assigned_brain_id) : "");
      sel.appendChild(opt);
    });
    if (cur && !seen[cur]) {
      var extra = document.createElement("option");
      extra.value = cur;
      extra.textContent = cur + " (saved)";
      sel.appendChild(extra);
    }
    sel.value = cur || "";
  }

  function renderPopup(node) {
    var pop = $("memPopup");
    if (!node || !node.item) { pop.classList.add("hidden"); return; }
    var it = node.item;
    var secret = it.sensitivity === "secret";
    var regInfo = (FG.REGIONS && FG.REGIONS[it.brain_region]) || { label: it.brain_region };

    $("popBadge").textContent = regInfo.label + " · " + it.kind + (it.lesson_stage ? " (" + it.lesson_stage + ")" : "");
    $("popTitle").textContent = secret ? "[secret]" : (it.title || ("Memory #" + it.id));
    $("popMeta").textContent = [it.topic_path || "Unfiled", "Trust: " + Math.round((it.trust_score || 1) * 100) + "%", it.tier ? "Tier: " + it.tier : ""].filter(Boolean).join(" · ");

    var det = $("popDetails");
    det.innerHTML = "";
    function row(k, v) {
      if (v == null || v === "") return;
      var d = document.createElement("div");
      d.className = "pop-detail-item";
      d.innerHTML = '<span class="pop-detail-label">' + k + '</span><span class="pop-detail-val">' + String(v) + "</span>";
      det.appendChild(d);
    }
    row("Identifier", "#" + it.id);
    row("Brain Region", regInfo.label);
    row("Trust Score", Math.round((it.trust_score || 1) * 100) + "%");
    if (it.lesson_stage) {
      row("Mastery Gate", it.lesson_stage + " (" + (it.success_count || 0) + " wins / " + (it.failure_count || 0) + " failures)");
    }

    var bdBox = $("popBreakdown");
    bdBox.innerHTML = "";
    bdBox.classList.add("hidden");
    if (node.scoreBreakdown) {
      bdBox.classList.remove("hidden");
      var bd = node.scoreBreakdown;
      var line = document.createElement("div");
      line.className = "pop-extra-row";
      line.innerHTML = '<div class="pop-extra-label">Last Recall Score Breakdown</div><div class="pop-extra-val">' +
        "Reranker: " + Number(bd.rerank || 0).toFixed(2) +
        " · Semantic Vector: " + Number(bd.vec_text || 0).toFixed(2) +
        " · Keyword Match: " + Number(bd.bm25 || 0).toFixed(2) +
        " · Convergence Bonus: +" + Number(bd.convergence || 0).toFixed(2) +
        " · Final Score: " + Number(bd.final_score || 0).toFixed(3) + "</div>";
      bdBox.appendChild(line);
    }

    var schemaBox = $("popSchemaSection");
    if (schemaBox) {
      schemaBox.innerHTML = "";
      schemaBox.classList.add("hidden");
      var ms = it.model_schema;
      if (!secret && ms && typeof ms === "object") {
        var sFields = [
          ["Citation", ms.primary_citation],
          ["Taxonomy", ms.taxonomy_class],
          ["Parameterization", ms.parameterization],
          ["Covariance", ms.dimensionality_caveat],
          ["Attribution", ms.attribution_scope],
          ["Limits", Array.isArray(ms.limiting_cases) && ms.limiting_cases.length ? ms.limiting_cases.join("; ") : null],
        ].filter(function (f) { return f[1]; });
        if (sFields.length) {
          schemaBox.classList.remove("hidden");
          var sDet = document.createElement("details");
          sDet.open = true;
          var sSum = document.createElement("summary");
          sSum.className = "pop-extra-label";
          sSum.style.cursor = "pointer";
          sSum.textContent = "Model Schema";
          sDet.appendChild(sSum);
          sFields.forEach(function (f) {
            var r = document.createElement("div");
            r.className = "pop-extra-val";
            r.style.marginTop = "4px";
            r.innerHTML = "<b>" + f[0] + ":</b> " + String(f[1]).replace(/</g, "&lt;");
            sDet.appendChild(r);
          });
          schemaBox.appendChild(sDet);
        }
      }
    }

    var colBox = $("popCollisionsSection");
    if (colBox) {
      colBox.innerHTML = "";
      colBox.classList.add("hidden");
      var cols = (!secret && state.brain && state.brain.getCollisionEdgesForNode)
        ? state.brain.getCollisionEdgesForNode(it.id)
        : [];
      if (cols.length) {
        colBox.classList.remove("hidden");
        var cDet = document.createElement("details");
        cDet.open = true;
        var cSum = document.createElement("summary");
        cSum.className = "pop-extra-label";
        cSum.style.cursor = "pointer";
        cSum.textContent = "Cross-Memory Collisions (" + cols.length + ")";
        cDet.appendChild(cSum);
        cols.forEach(function (c) {
          var itemDiv = document.createElement("div");
          itemDiv.style.marginTop = "6px";
          var b = document.createElement("span");
          b.className = "col-badge col-" + c.rel;
          b.textContent = c.rel;
          itemDiv.appendChild(b);
          var txt = document.createElement("span");
          txt.className = "pop-extra-val";
          txt.textContent = c.reason || "(active collision edge)";
          itemDiv.appendChild(txt);
          if (c.peerNode) {
            var pBtn = document.createElement("button");
            pBtn.type = "button";
            pBtn.className = "col-peer-btn";
            pBtn.textContent = "→ " + (c.peerNode.item.title || ("Memory #" + c.peerId)).slice(0, 46);
            pBtn.onclick = function () {
              if (state.brain.flyTo) state.brain.flyTo(c.peerNode);
              if (state.brain.firePathBolt) {
                state.brain.firePathBolt([it.id, c.peerNode.item.id], "#f59e0b");
                setFiringStatus("Collision Link Firing", "active");
                scheduleIdleStatusReset(5000);
              }
              renderPopup(c.peerNode);
            };
            itemDiv.appendChild(document.createElement("br"));
            itemDiv.appendChild(pBtn);
          }
          cDet.appendChild(itemDiv);
        });
        colBox.appendChild(cDet);
      }
    }

    $("popBody").textContent = secret ? "[secret — content hidden]" : (FG.redactText ? FG.redactText(it.text || it.snippet || "(no text)") : (it.text || it.snippet || "(no text)"));

    var mediaBox = $("popMedia");
    mediaBox.innerHTML = "";
    mediaBox.classList.add("hidden");
    if (!secret && it.media && state.data && state.data.baseUrl) {
      var brainQ = "brain=" + encodeURIComponent(FG.api.getActiveBrain());
      var url = state.data.baseUrl + it.media.url;
      mediaBox.classList.remove("hidden");
      if (it.media.kind === "image") {
        var img = document.createElement("img");
        img.src = url + "?thumb=1&" + brainQ;
        mediaBox.appendChild(img);
      } else if (it.media.kind === "audio") {
        var aud = document.createElement("audio");
        aud.controls = true; aud.src = url + "?" + brainQ; aud.style.width = "100%";
        mediaBox.appendChild(aud);
      } else if (it.media.kind === "video") {
        var vid = document.createElement("video");
        vid.controls = true; vid.preload = "metadata"; vid.src = url + "?" + brainQ;
        mediaBox.appendChild(vid);
      }
    }

    var rawId = (it.id >= 1000000000) ? (it.id % 1000000000) : it.id;
    var actBox = $("popActions");
    actBox.innerHTML = "";
    if (it.lesson_stage && state.data && state.data.baseUrl) {
      var btnWin = document.createElement("button");
      btnWin.className = "btn btn-accent";
      btnWin.textContent = "✓ Mark Successful";
      btnWin.setAttribute("data-tip", "Record Lesson Success|Counts one verified win toward graduating this lesson through the Mastery Gate.");
      btnWin.onclick = function () {
        FG.api.reportOutcome(state.data.baseUrl, rawId, "success").then(function () { loadBrain(state.filters.priv); });
      };
      var btnFail = document.createElement("button");
      btnFail.className = "btn";
      btnFail.textContent = "✕ Mark Failed";
      btnFail.setAttribute("data-tip", "Record Lesson Failure|Lowers trust and may quarantine this lesson in the Amygdala if failures repeat.");
      btnFail.onclick = function () {
        FG.api.reportOutcome(state.data.baseUrl, rawId, "failure").then(function () { loadBrain(state.filters.priv); });
      };
      actBox.appendChild(btnWin);
      actBox.appendChild(btnFail);
    }

    var matchingTraces = findTracesForMemory(rawId);
    if (matchingTraces.length && state.retrace) {
      var btnTraceMem = document.createElement("button");
      btnTraceMem.className = "btn";
      btnTraceMem.textContent = "↺ Retrace Memory (" + matchingTraces.length + ")";
      btnTraceMem.setAttribute("data-tip", "Retrace This Memory|Opens the most recent recall call that included this memory so you can ride its 3D path.");
      btnTraceMem.onclick = function () {
        var tr = matchingTraces[0];
        if ($("retraceDrawer")) $("retraceDrawer").classList.remove("hidden");
        selectRetraceCall(tr, false);
        state.retrace.focusMemoryInTrace(tr, rawId, { autoplay: false });
        renderInternLegend();
        renderRetraceMemories();
        syncRetraceControls();
      };
      actBox.appendChild(btnTraceMem);
    }

    pop.classList.remove("hidden");
  }

  function traceContainsMemory(tr, itemId) {
    if (!tr || itemId == null) return false;
    if ((tr.selected_ids || []).indexOf(itemId) >= 0) return true;
    if ((tr.convergence_ids || []).indexOf(itemId) >= 0) return true;
    var ihs = tr.intern_hits || [];
    for (var i = 0; i < ihs.length; i++) {
      if ((ihs[i].node_ids || []).indexOf(itemId) >= 0) return true;
    }
    var edges = tr.spreading_edges || [];
    for (var j = 0; j < edges.length; j++) {
      if (edges[j][0] === itemId || edges[j][1] === itemId) return true;
    }
    return false;
  }

  function findTracesForMemory(itemId) {
    return (state.traces || []).filter(function (tr) { return traceContainsMemory(tr, itemId); });
  }

  function applyFilters() {
    if (!state.brain || !state.data) return;
    var collisionNodeIds = null;
    if (state.filters.collisionsOnly) {
      collisionNodeIds = {};
      var rels = { contradicts: 1, collides_at_limit: 1, incompatible_parameterization: 1, caveat_for: 1 };
      (state.data.edges || []).forEach(function (e) {
        if (rels[e.rel]) {
          collisionNodeIds[e.src] = true;
          collisionNodeIds[e.dst] = true;
        }
      });
    }
    var vis = state.brain.applyFilter(function (it) {
      if (!state.filters.priv && it.sensitivity === "private") return false;
      if (state.filters.region !== "all" && it.brain_region !== state.filters.region) return false;
      if (state.filters.type === "playbook" && it.kind !== "playbook" && it.kind !== "lesson") return false;
      if (state.filters.type === "ephemeral" && it.ephemeral !== 1) return false;
      if (state.filters.type === "pinned" && it.pinned !== 1) return false;
      if (collisionNodeIds && !collisionNodeIds[it.id]) return false;
      return true;
    });
    if ($("visCount")) $("visCount").textContent = vis + " / " + (state.data.items || []).length;
  }

  function updateStats() {
    if (!state.data) return;
    var items = state.data.items || [];
    var st = state.data.stats || {};
    $("stItems").textContent = st.items != null ? st.items : items.length;
    $("stLinks").textContent = st.links != null ? st.links : (state.data.edges || []).length;
    $("stGraduated").textContent = items.filter(function (x) { return x.lesson_stage === "graduated"; }).length;
    $("stCandidates").textContent = items.filter(function (x) { return x.lesson_stage === "candidate" || x.lesson_stage === "probationary"; }).length;
    var tiers = st.by_tier || {};
    var tot = Math.max(1, (tiers.hot || 0) + (tiers.warm || 0) + (tiers.cold || 0));
    $("tbHot").style.width = Math.round(((tiers.hot || 0) / tot) * 100) + "%";
    $("tbWarm").style.width = Math.round(((tiers.warm || 0) / tot) * 100) + "%";
    $("tbCold").style.width = Math.round(((tiers.cold || 0) / tot) * 100) + "%";
  }

  function clearSearchFocusUI() {
    if (state.brain) state.brain.clearSearchFocus();
    if ($("btnClearFocus")) $("btnClearFocus").classList.add("hidden");
    setFiringStatus("Brain Idle", "idle");
  }

  function mediaBadgeForTrace(trace) {
    if (!state.data || !Array.isArray(state.data.items)) return "";
    var byId = {};
    state.data.items.forEach(function (it) { byId[it.id] = it; });
    var ids = (trace.selected_ids || []).concat(trace.convergence_ids || []);
    var hasImg = false, hasAud = false, hasVid = false;
    ids.forEach(function (id) {
      var it = byId[id];
      if (!it) return;
      var mk = (it.media && it.media.kind) || it.kind;
      if (mk === "image") hasImg = true;
      else if (mk === "audio") hasAud = true;
      else if (mk === "video") hasVid = true;
    });
    return (hasImg ? "🖼" : "") + (hasAud ? "🎵" : "") + (hasVid ? "🎬" : "");
  }

  function formatTraceTime(tsSec) {
    if (!tsSec) return "";
    var d = new Date(tsSec * 1000);
    return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
  }

  function upsertTraceRecord(rec) {
    if (!rec || !rec.recall_id) return;
    state.traces = state.traces.filter(function (t) { return t.recall_id !== rec.recall_id; });
    state.traces.unshift(rec);
    state.traces = state.traces.slice(0, 50);
  }

  function replayTraceOnBrain(trace) {
    if (!trace || !state.brain) return;
    state.brain.beginSearchFocus(trace.query || "");
    if ($("btnClearFocus")) $("btnClearFocus").classList.add("hidden");
    setFiringStatus("Retracing: " + (trace.query || "").slice(0, 48), "active");
    scheduleIdleStatusReset(5000);
    (trace.intern_hits || []).forEach(function (ih, idx) {
      setTimeout(function () {
        state.brain.fireFromIntern(ih.intern, ih.node_ids, ih.color);
      }, idx * 70);
    });
    if ((trace.spreading_edges || []).length) {
      setTimeout(function () {
        state.brain.fireEdges(trace.spreading_edges, "#34d399");
      }, 240);
    }
    if ((trace.convergence_ids || []).length) {
      setTimeout(function () {
        state.brain.fireNodes(trace.convergence_ids, "#facc15");
      }, 420);
    }
    if ((trace.selected_ids || []).length) {
      setTimeout(function () {
        state.brain.reportToResearcher(trace.selected_ids, "#ffffff", trace.scores || {});
      }, 600);
    }
  }

  var BRAIN_PART_LABELS = {
    researcher: "Prefrontal Cortex",
    permanent: "Neocortex",
    visual: "Occipital Lobe",
    archivist: "Temporal Lobe",
    associator: "Hippocampus",
    connector: "Corpus Callosum",
    historian: "Basal Ganglia",
    auditor: "Amygdala",
  };

  function brainPartLabel(key) {
    return BRAIN_PART_LABELS[key] || key;
  }

  function renderRetraceMemories() {
    var box = $("rtMemories");
    if (!box || !state.retrace) return;
    box.innerHTML = "";
    var stops = state.retrace.getStops();
    var st = state.retrace.getStatus();
    if (!stops.length) {
      var empty = document.createElement("div");
      empty.className = "ops-card-meta";
      empty.textContent = "No matching memory nodes currently loaded in view.";
      box.appendChild(empty);
      return;
    }
    stops.forEach(function (stop, idx) {
      var it = stop.item || {};
      var secret = it.sensitivity === "secret";
      var mk = (it.media && it.media.kind) || it.kind;
      var icon = mk === "image" ? "🖼 " : (mk === "audio" ? "🎵 " : (mk === "video" ? "🎬 " : ""));
      var rankNum = (stop.rank != null ? stop.rank : idx) + 1;
      var btn = document.createElement("button");
      btn.className = "rt-mem-item" + (st.stopIndex === idx ? " active" : "");
      btn.style.borderLeftColor = stop.color || "#38bdf8";

      var tRow = document.createElement("div");
      tRow.className = "rt-mem-title";
      var left = document.createElement("span");
      var rankPill = document.createElement("span");
      rankPill.className = "rt-rank-pill" + (rankNum === 1 ? " top1" : "");
      rankPill.textContent = "#" + rankNum;
      left.appendChild(rankPill);
      left.appendChild(document.createTextNode(icon + (secret ? "[secret]" : (it.title || ("Memory #" + it.id)))));
      var right = document.createElement("span");
      right.style.color = "#94a3b8";
      var itReg = (FG.REGIONS && FG.REGIONS[it.brain_region] && FG.REGIONS[it.brain_region].label) || it.brain_region || "";
      right.textContent = itReg;
      tRow.appendChild(left);
      tRow.appendChild(right);

      var mRow = document.createElement("div");
      mRow.className = "rt-mem-meta";
      var sc = stop.score && stop.score.final_score != null ? ("Score " + Number(stop.score.final_score).toFixed(3)) : "";
      var flagged = (stop.interns && stop.interns.length) ? ("Signaled by: " + stop.interns.map(brainPartLabel).join(", ")) : "Prefrontal Cortex selection";
      mRow.textContent = [flagged, sc, "Trust " + Math.round((it.trust_score != null ? it.trust_score : 1) * 100) + "%"].filter(Boolean).join(" · ");

      btn.setAttribute("data-tip", "Jump to Memory #" + rankNum + "|Moves the 3D fly-through camera directly to this memory stop and opens its full details.");
      btn.appendChild(tRow);
      btn.appendChild(mRow);
      btn.onclick = function () {
        state.retrace.jumpToStop(idx);
        if (stop.node) renderPopup(stop.node);
        renderRetraceMemories();
      };
      box.appendChild(btn);
    });
  }

  function renderRetraceList() {
    var listEl = $("rtCallList");
    if (!listEl) return;
    var q = ($("rtFilter") && $("rtFilter").value || "").trim().toLowerCase();
    var filtered = state.traces.filter(function (t) {
      if (!q) return true;
      return (t.query || "").toLowerCase().includes(q) ||
        (t.intent || "").toLowerCase().includes(q) ||
        (t.source || "").toLowerCase().includes(q);
    });
    if ($("rtCount")) {
      $("rtCount").textContent = filtered.length + " of " + state.traces.length + " recent call(s) · Click to inspect & ride";
    }
    listEl.innerHTML = "";
    if (!filtered.length) {
      var emp = document.createElement("div");
      emp.className = "ops-card-meta";
      emp.textContent = "No recall traces yet. Run a recall query in the search bar or via MCP/CLI.";
      listEl.appendChild(emp);
      return;
    }
    filtered.forEach(function (tr) {
      var btn = document.createElement("button");
      btn.className = "rt-call-card" + (state.activeTraceId === tr.recall_id ? " active" : "");
      btn.setAttribute("data-tip", "Load Recall Trace|Focuses the 3D brain on this recall query and prepares the Prefrontal Cortex fly-through path.");

      var qDiv = document.createElement("div");
      qDiv.className = "rt-call-query";
      var mIcon = mediaBadgeForTrace(tr);
      qDiv.textContent = (mIcon ? (mIcon + " ") : "") + (tr.query || "(empty query)");

      var mDiv = document.createElement("div");
      mDiv.className = "rt-call-meta";
      var left = document.createElement("span");
      left.textContent = [tr.source || "engine", tr.intent || "recall", (tr.item_count || (tr.selected_ids || []).length) + " hits"].join(" · ");
      var right = document.createElement("span");
      right.textContent = [formatTraceTime(tr.created_at), Number(tr.total_ms || 0).toFixed(1) + " milliseconds"].filter(Boolean).join(" · ");
      mDiv.appendChild(left);
      mDiv.appendChild(right);

      btn.appendChild(qDiv);
      btn.appendChild(mDiv);
      btn.onclick = function () {
        selectRetraceCall(tr, false);
      };
      listEl.appendChild(btn);
    });
  }

  function renderInternLegend() {
    var box = $("rtInternLegend");
    if (!box || !state.retrace) return;
    box.innerHTML = "";
    var summary = state.retrace.getInternSummary ? state.retrace.getInternSummary() : [];
    if (!summary.length) {
      var none = document.createElement("span");
      none.className = "ops-card-meta";
      none.textContent = "No region signals recorded.";
      box.appendChild(none);
      return;
    }
    summary.forEach(function (s) {
      var chip = document.createElement("span");
      chip.className = "rt-path-pill";
      chip.style.cursor = "default";
      var dot = document.createElement("span");
      dot.className = "rt-path-dot";
      dot.style.background = s.color;
      var lbl = document.createElement("span");
      lbl.textContent = s.label + " (" + s.count + ")";
      chip.appendChild(dot);
      chip.appendChild(lbl);
      box.appendChild(chip);
    });
  }

  function setRetraceDrawerView(view) {
    var hasTrace = !!(state.retrace && state.retrace.hasTrace && state.retrace.hasTrace());
    var showDetail = view === "detail" && hasTrace;
    if ($("rtListView")) $("rtListView").classList.toggle("hidden", showDetail);
    if ($("rtDetailView")) $("rtDetailView").classList.toggle("hidden", !showDetail);
    if ($("rtActiveBanner")) {
      $("rtActiveBanner").classList.toggle("hidden", !hasTrace || showDetail);
    }
    if ($("rtActiveTitle") && hasTrace && state.retrace.getStatus) {
      var st = state.retrace.getStatus();
      $("rtActiveTitle").textContent = "Active: " + (st.query || "Recall Trace");
    }
  }

  function exitRetraceSession() {
    if (state.retrace) state.retrace.clear();
    state.activeTraceId = null;
    if ($("retraceBar")) $("retraceBar").classList.add("hidden");
    if ($("rtActiveBanner")) $("rtActiveBanner").classList.add("hidden");
    setRetraceDrawerView("list");
    clearSearchFocusUI();
    renderRetraceList();
  }

  function selectRetraceCall(trace, autoplay) {
    if (!trace || !state.retrace) return;
    state.activeTraceId = trace.recall_id;
    // Focus brain without firing thick blinding beam bursts across the viewport
    state.brain.beginSearchFocus(trace.query || "");
    if ($("btnClearFocus")) $("btnClearFocus").classList.remove("hidden");
    setFiringStatus("Retracing: " + (trace.query || "").slice(0, 48), "active");

    state.retrace.loadTrace(trace, { autoplay: !!autoplay });
    if ($("retraceBar")) $("retraceBar").classList.remove("hidden");
    if ($("rtDetailQuery")) $("rtDetailQuery").textContent = trace.query || "(query)";
    if ($("rtDetailMeta")) {
      var interns = (trace.intern_hits || []).map(function (h) { return brainPartLabel(h.intern) + "(" + (h.node_ids || []).length + ")"; }).join(" · ");
      $("rtDetailMeta").textContent = [trace.intent, trace.source, Number(trace.total_ms || 0).toFixed(1) + " milliseconds", interns].filter(Boolean).join(" · ");
    }
    setRetraceDrawerView("detail");
    renderRetraceList();
    renderInternLegend();
    renderRetraceMemories();
    syncRetraceControls();
  }

  function syncRetraceControls() {
    if (!state.retrace) return;
    var st = state.retrace.getStatus();
    if ($("rtBarPlay")) $("rtBarPlay").textContent = st.playing ? "⏸ Pause" : "▶ Play";
    if ($("rtBarLead")) {
      var paceTxt = st.playing ? (" · " + Number(st.paceMul || 1).toFixed(1) + "× pace") : "";
      $("rtBarLead").textContent = "★ " + st.stopCount + (st.stopCount === 1 ? " stop" : " stops") + paceTxt;
    }
    if ($("rtScrub")) $("rtScrub").value = Math.round((st.progress || 0) * 1000);
    if ($("rtBarCam")) $("rtBarCam").textContent = st.cameraMode === "orbit" ? "Free Orbit" : "Ride Along";
    if ($("rtBarLines")) {
      $("rtBarLines").textContent = st.showInternLines ? "Lines: On" : "Lines: Off";
      $("rtBarLines").classList.toggle("btn-toggle-on", !!st.showInternLines);
    }
    if ($("rtBarLoop")) {
      $("rtBarLoop").textContent = st.loop ? "Loop: On" : "Loop: Off";
      $("rtBarLoop").classList.toggle("btn-toggle-on", !!st.loop);
    }
    if ($("rtBarMute")) $("rtBarMute").textContent = st.muted ? "🔇 Muted" : "🔊 Audio";
    if ($("rtSpeedSlider")) $("rtSpeedSlider").value = st.speed;
    if ($("rtSpeedVal")) $("rtSpeedVal").textContent = Number(st.speed).toFixed(2) + "×";
    if ($("rtNowLabel")) {
      if (st.activeStop && st.activeStop.item) {
        var title = st.activeStop.item.sensitivity === "secret" ? "[secret]" : (st.activeStop.item.title || "");
        $("rtNowLabel").textContent = "#" + (st.stopIndex + 1) + "/" + st.stopCount + " · " + title;
      } else if (st.hasTrace) {
        $("rtNowLabel").textContent = (st.playing ? "Riding: " : "Ready: ") + (st.query || "").slice(0, 28);
      } else {
        $("rtNowLabel").textContent = "No trace loaded";
      }
    }
    syncNavbarZoom();
  }

  function syncNavbarZoom() {
    var sl = $("navZoomSlider");
    var val = $("navZoomVal");
    if (!sl || !val) return;
    if (state.retrace && state.retrace.isDrivingDesktopCamera && state.retrace.isDrivingDesktopCamera()) {
      var bo = state.retrace.getRideBackoff ? state.retrace.getRideBackoff() : 1.4;
      var pct = Math.round(((bo - 0.45) / (4.5 - 0.45)) * 100);
      sl.value = Math.max(0, Math.min(100, pct));
      val.textContent = Number(bo).toFixed(1) + "×";
    } else if (state.brain && state.brain.getZoomNorm) {
      var zn = state.brain.getZoomNorm();
      sl.value = Math.round(zn * 100);
      val.textContent = (0.3 + zn * 2.7).toFixed(1) + "×";
    }
  }

  function loadTraces() {
    var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
    return FG.api.loadTraces(base, 50).then(function (res) {
      var list = (res && Array.isArray(res.traces)) ? res.traces : [];
      if (list.length) {
        state.traces = list.slice(0, 50);
      }
      renderRetraceList();
      return state.traces;
    });
  }

  function runDemoTrace(query) {
    if (!state.brain || !state.data) return;
    var q = query.toLowerCase();
    var allNodes = state.brain.getAllNodes();
    var matched = allNodes.filter(function (n) {
      return n.item && (
        (n.item.title || "").toLowerCase().includes(q) ||
        (n.item.text || "").toLowerCase().includes(q) ||
        (n.item.brain_region || "").toLowerCase().includes(q)
      );
    }).map(function (n) { return n.item.id; });
    if (!matched.length) matched = allNodes.slice(0, 4).map(function (n) { return n.item.id; });

    var ridDemo = "demo-" + Date.now();
    handleTelemetryEvent({ type: "recall_start", recall_id: ridDemo, query: query, intent: "demo_trace", source: "demo" });
    var edges = (state.data.edges || []).map(function (e) { return [e.src, e.dst]; });
    handleTelemetryEvent({ type: "intern_hit", recall_id: ridDemo, intern: "permanent", color: "#60a5fa", node_ids: matched.slice(0, 2) });
    handleTelemetryEvent({ type: "intern_hit", recall_id: ridDemo, intern: "archivist", color: "#fb923c", node_ids: matched.slice(0, 3) });
    handleTelemetryEvent({ type: "intern_hit", recall_id: ridDemo, intern: "associator", color: "#a855f7", node_ids: matched.slice(1, 4) });
    handleTelemetryEvent({ type: "intern_hit", recall_id: ridDemo, intern: "connector", color: "#34d399", node_ids: matched.slice(0, 2) });
    if (edges.length) handleTelemetryEvent({ type: "spreading_edge", recall_id: ridDemo, edges: edges.slice(0, 6) });
    handleTelemetryEvent({ type: "rerank_done", recall_id: ridDemo, selected_ids: matched.slice(0, 3), scores: {} });
    handleTelemetryEvent({ type: "brief_ready", recall_id: ridDemo, total_ms: 1.4, item_count: matched.length });
  }

  function handleTelemetryEvent(ev) {
    if (!ev || !state.brain) return;
    var delayMult = 1.0 / (state.playbackSpeed || 1.0);
    if (ev.type === "recall_start") {
      if (ev.intent !== "sleep_consolidation") {
        state.brain.beginSearchFocus(ev.query);
        if ($("btnClearFocus")) $("btnClearFocus").classList.add("hidden");
        if (ev.recall_id) {
          state.liveTraceBuf[ev.recall_id] = {
            recall_id: ev.recall_id,
            query: ev.query || "",
            intent: ev.intent || "recall",
            source: ev.source || "engine",
            created_at: Math.floor(Date.now() / 1000),
            total_ms: 0,
            item_count: 0,
            intern_hits: [],
            spreading_edges: [],
            convergence_ids: [],
            selected_ids: [],
            scores: {},
          };
        }
      }
      setFiringStatus("Tracing: " + ev.intent, "active");
      scheduleIdleStatusReset(5000);
    } else if (ev.type === "intern_hit") {
      if (ev.recall_id && state.liveTraceBuf[ev.recall_id]) {
        state.liveTraceBuf[ev.recall_id].intern_hits.push({
          intern: ev.intern,
          color: ev.color,
          node_ids: ev.node_ids || [],
          t_offset_ms: ev.t_offset_ms || 0,
        });
      }
      setTimeout(function () {
        if (ev.intern === "sleep") {
          state.brain.fireNodes(ev.node_ids, ev.color);
        } else {
          state.brain.fireFromIntern(ev.intern, ev.node_ids, ev.color);
        }
      }, Math.round(140 * delayMult));
    } else if (ev.type === "spreading_edge") {
      if (ev.recall_id && state.liveTraceBuf[ev.recall_id]) {
        state.liveTraceBuf[ev.recall_id].spreading_edges = ev.edges || [];
      }
      setTimeout(function () {
        state.brain.fireEdges(ev.edges, "#34d399");
      }, Math.round(520 * delayMult));
    } else if (ev.type === "convergence") {
      if (ev.recall_id && state.liveTraceBuf[ev.recall_id]) {
        state.liveTraceBuf[ev.recall_id].convergence_ids = ev.node_ids || [];
      }
      setTimeout(function () {
        state.brain.fireNodes(ev.node_ids, "#facc15");
      }, Math.round(850 * delayMult));
    } else if (ev.type === "rerank_done") {
      if (ev.recall_id && state.liveTraceBuf[ev.recall_id]) {
        state.liveTraceBuf[ev.recall_id].selected_ids = ev.selected_ids || [];
        state.liveTraceBuf[ev.recall_id].scores = ev.scores || {};
      }
      setTimeout(function () {
        state.brain.reportToResearcher(ev.selected_ids, "#ffffff", ev.scores);
      }, Math.round(1180 * delayMult));
    } else if (ev.type === "brief_ready") {
      if (ev.recall_id && state.liveTraceBuf[ev.recall_id]) {
        var buf = state.liveTraceBuf[ev.recall_id];
        buf.total_ms = ev.total_ms || 0;
        buf.item_count = ev.item_count || buf.selected_ids.length;
        upsertTraceRecord(buf);
        state.activeTraceId = buf.recall_id;
        delete state.liveTraceBuf[ev.recall_id];
        renderRetraceList();
        if (state.data && state.data.baseUrl) loadTraces();
      }
      setTimeout(function () {
        var ms = Number(ev.total_ms || 0).toFixed(1);
        setFiringStatus("Ready (" + ms + " ms)", "idle");
        scheduleIdleStatusReset(2500);
      }, Math.round(2100 * delayMult));
    } else if (ev.type === "attention_poke") {
      if (state.data && Array.isArray(state.data.items)) {
        var pfcIds = state.data.items
          .filter(function (it) { return it.brain_region === "pfc"; })
          .slice(0, 6)
          .map(function (it) { return it.id; });
        if (pfcIds.length && state.brain.fireNodes) {
          state.brain.fireNodes(pfcIds, "#facc15");
        }
      }
      setFiringStatus("Attention: " + (ev.title || "").slice(0, 44), "active");
      scheduleIdleStatusReset(5000);
    } else if (ev.type === "curiosity_spark") {
      if (state.data && Array.isArray(state.data.items) && state.brain) {
        var neoIds = state.data.items
          .filter(function (it) { return it.brain_region === "neocortex" || it.id === ev.source_item_id; })
          .slice(0, 8)
          .map(function (it) { return it.id; });
        if (state.brain.fireCuriosityWave) {
          state.brain.fireCuriosityWave(ev.source_item_id, neoIds, null);
        } else if (neoIds.length && state.brain.fireNodes) {
          state.brain.fireNodes(neoIds, "#38bdf8");
        }
      }
      setFiringStatus("Curiosity Spark: " + (ev.title || "").slice(0, 48), "curiosity");
      scheduleIdleStatusReset(5000);
    } else if (ev.type === "discovery_ready") {
      setFiringStatus("Discovery Ready: " + (ev.title || "").slice(0, 48), "curiosity");
      scheduleIdleStatusReset(5000);
      loadBrain(state.filters.priv, { preserveCamera: true }).then(function () {
        if (state.brain && ev.item_id != null) {
          if (state.brain.fireCuriosityWave) state.brain.fireCuriosityWave(null, [], ev.item_id);
          if (state.brain.lockInNode) state.brain.lockInNode(ev.item_id, true);
        }
      });
      if (state.data && state.data.baseUrl) loadTraces();
      if ($("opsDrawer") && !$("opsDrawer").classList.contains("hidden") && (state.opsTab === "discoveries" || state.opsTab === "pokes")) {
        if (state.refreshOpsDrawer) state.refreshOpsDrawer();
      }
    } else if (ev.type === "self_taste_updated") {
      if ($("opsDrawer") && !$("opsDrawer").classList.contains("hidden") && state.opsTab === "self") {
        if (state.refreshOpsDrawer) state.refreshOpsDrawer();
      }
    } else if (
      ev.type === "consolidation_migrate" ||
      ev.type === "memory_created" ||
      ev.type === "lesson_progress" ||
      ev.type === "memory_quarantined"
    ) {
      scheduleLiveBrainRefresh(ev);
    }
  }

  function setSleepDatalist(models) {
    var dl = $("sleepModelOptions");
    if (!dl) return;
    dl.innerHTML = "";
    (models || []).forEach(function (m) {
      var opt = document.createElement("option");
      opt.value = m;
      dl.appendChild(opt);
    });
  }

  function updateSleepProviderVisibility(provider) {
    var box = $("sleepLlmFields");
    if (!box) return;
    box.classList.toggle("hidden", provider === "cpu_default");
  }

  function syncSettingsUI(baseUrl) {
    $("setAutoRotate").checked = !!state.settings.autoRotate;
    $("setRotateSpeed").value = state.settings.rotateSpeed;
    $("valRotateSpeed").textContent = Number(state.settings.rotateSpeed).toFixed(2);
    $("setShowLabels").checked = state.settings.showLabels !== false;
    if ($("setShowTeam")) $("setShowTeam").checked = state.settings.showTeam !== false;
    $("setShowEdges").checked = state.settings.showEdges !== false;
    $("setShowCortex").checked = state.settings.showCortex !== false;
    if ($("setDefRideSpeed")) {
      $("setDefRideSpeed").value = state.settings.defRideSpeed != null ? state.settings.defRideSpeed : 0.5;
      if ($("valDefRideSpeed")) $("valDefRideSpeed").textContent = Number($("setDefRideSpeed").value).toFixed(2);
    }
    if ($("setDefRideCam")) $("setDefRideCam").value = state.settings.defRideCam || "ride";
    if ($("setDefRideLines")) $("setDefRideLines").checked = state.settings.defRideLines !== false;
    if ($("setDefRideLoop")) $("setDefRideLoop").checked = !!state.settings.defRideLoop;
    if ($("setDefDemoRedact")) {
      $("setDefDemoRedact").checked = !!state.settings.defDemoRedact;
      FG.demoMode = !!state.settings.defDemoRedact;
      if ($("chkDemoMode")) $("chkDemoMode").checked = FG.demoMode;
    }

    if (!baseUrl) { $("storeSetStatus").textContent = "Demo mode (local viewer settings active)"; return; }
    FG.api.loadSettings(baseUrl).then(function (s) {
      if (!s) return;
      $("storeSetStatus").textContent = "Connected · Changes automatically save as your new default";
      function setR(id, valId, key) {
        if (s[key] != null && $(id)) {
          $(id).value = s[key];
          if (valId && $(valId)) $(valId).textContent = Number(s[key]).toFixed(2);
        }
      }
      function setV(id, key) { if (s[key] != null && $(id)) $(id).value = s[key]; }
      function setChk(id, key) { if (s[key] != null && $(id)) $(id).checked = !!s[key]; }

      setR("setIntPerm", "valIntPerm", "interns.permanent");
      setR("setIntVis", "valIntVis", "interns.visual");
      setR("setIntArch", "valIntArch", "interns.archivist");
      setR("setIntAssoc", "valIntAssoc", "interns.associator");
      setR("setIntConn", "valIntConn", "interns.connector");
      setR("setIntHist", "valIntHist", "interns.historian");
      setR("setIntAud", "valIntAud", "interns.auditor");
      setR("setAlphaConv", "valAlphaConv", "recall.alpha_conv");
      setR("setBetaSpread", "valBetaSpread", "recall.beta_spread");
      setR("setMmrLambda", "valMmrLambda", "recall.mmr_lambda");
      setR("setMinRerank", "valMinRerank", "recall.min_rerank_score");
      setR("setNearDup", "valNearDup", "media.near_dup");
      setR("setLinkThresh", "valLinkThresh", "media.link_threshold");
      setR("setMediaSalience", "valMediaSalience", "media.salience_threshold");
      setR("setFacesThreshold", "valFacesThresh", "faces.threshold");
      setR("setSleepTemp", "valSleepTemp", "sleep.temperature");
      setR("setCuriosityScoreCap", "valCuriosityScoreCap", "curiosity.score_cap");
      setR("setCuriosityMinSalience", "valCuriosityMinSal", "curiosity.min_salience");
      setR("setCuriosityInitTrust", "valCuriosityInitTrust", "curiosity.initial_research_trust");
      setR("setAttThresh", "valAttThresh", "attention.threshold");
      setR("setAmbSalience", "valAmbSalience", "ambient.min_salience");
      setR("setMaxFailRatio", "valMaxFailRatio", "mastery.max_failure_ratio");
      setR("setRsiMaxDrop", "valRsiMaxDrop", "rsi.max_heldout_drop");
      setR("setValueMinScore", "valValueMinScore", "value.min_score");

      setV("setRecallDepth", "recall.default_depth");
      setV("setRerankTopN", "recall.rerank_top_n");
      setV("setTokenBudget", "recall.default_token_budget");
      setV("setMaxPlaybooks", "recall.max_playbooks_packed");
      setV("setMediaSameEvent", "media.same_event_s");
      setChk("setMediaVad", "media.vad_enabled");
      setChk("setFacesAutoLink", "faces.auto_link");

      setV("setMinSucc", "mastery.min_successes");
      setV("setMinSess", "mastery.min_distinct_sessions");
      setV("setMinTrust", "mastery.min_trust");
      setV("setQuarThresh", "mastery.quarantine_threshold");
      setV("setSleepTimeout", "sleep.timeout_secs");
      setV("setSleepWinStart", "sleep.window_start");
      setV("setSleepWinEnd", "sleep.window_end");
      setV("setCuriosityMaxDay", "curiosity.max_pokes_per_day");
      setV("setCuriosityMaxHop", "curiosity.max_hop_depth");
      setV("setCuriosityMaxStubEdges", "curiosity.max_edges_for_stub");
      setV("setCuriosityAutonomy", "curiosity.autonomy");
      setV("setCuriosityTemperament", "curiosity.base_temperament");
      setChk("setCuriosityEnabled", "curiosity.enabled");
      setChk("setCuriosityIdleOnly", "curiosity.idle_only");
      setChk("setCuriosityDreamInSleep", "curiosity.dream_in_sleep");
      setChk("setSelfModelEnabled", "curiosity.self_model_enabled");

      if ($("setCuriosityProactivity") && s["curiosity.proactivity"] != null) {
        var pv = Number(s["curiosity.proactivity"]);
        $("setCuriosityProactivity").value = pv;
        if ($("valCuriosityProactivity")) $("valCuriosityProactivity").textContent = pv.toFixed(2);
        if ($("valCuriosityBand")) {
          $("valCuriosityBand").textContent = pv <= 0 ? "silent" : (pv <= 0.35 ? "digest" : (pv <= 0.70 ? "selective" : "eager"));
        }
      }

      setChk("setAttEnabled", "attention.enabled");
      setV("setAttExecutor", "attention.executor");
      state.savedHermesProfile = s["attention.hermes_profile"] || "";
      populateHermesProfileSelect(state.savedHermesProfile);
      setChk("setAttHermesDesktop", "attention.hermes_desktop");
      setChk("setAttHermesYolo", "attention.hermes_yolo");
      setV("setAttHermesSessionMode", "attention.hermes_session_mode");
      setV("setAttBin", "attention.executor_bin");
      setV("setAttModel", "attention.executor_model");
      setV("setAttArgs", "attention.executor_args");
      setV("setAttAutonomy", "attention.default_autonomy");
      setChk("setAttDesktopNotify", "attention.desktop_notify");
      setV("setAttNotifyCmd", "attention.notify_cmd");
      setV("setAttWebhook", "attention.webhook_url");
      setV("setAttCmd", "attention.executor_cmd");
      setV("setAttQuietStart", "attention.quiet_start");
      setV("setAttQuietEnd", "attention.quiet_end");
      setChk("setAttIgnoreQuiet", "attention.ignore_quiet_hours");
      setV("setAttTickSecs", "attention.tick_secs");
      setV("setAttCadence", "attention.cadence_hours");
      setV("setAttMaxAttempts", "attention.max_attempts");
      setV("setAttTimeoutSecs", "attention.dispatch_timeout_secs");
      setV("setAttMaxPerTick", "attention.max_per_tick");
      setV("setAttMaxConcurrent", "attention.max_concurrent");
      setV("setAttIdleMaxConcurrent", "attention.idle_max_concurrent");
      setV("setProjStallDays", "projects.stall_days");

      setChk("setAmbEnabled", "ambient.enabled");
      setV("setAmbPoll", "ambient.poll_secs");
      setChk("setAmbExtractLessons", "ambient.auto_extract_lessons");
      setChk("setAmbExtractPokes", "ambient.auto_extract_pokes");
      setChk("setAmbExtractSim", "ambient.auto_extract_sim");

      setChk("setRsiEnabled", "rsi.enabled");
      setChk("setRsiAutoSleep", "rsi.auto_tune_recall_in_sleep");
      setChk("setRsiAutoApply", "rsi.auto_apply_cpu_weights");
      setV("setRsiLatency", "rsi.latency_budget_ms");
      setChk("setRsiPromptEvo", "rsi.allow_prompt_evolution");
      setChk("setRsiVerifierSynth", "rsi.allow_verifier_synthesis");

      var iprov = s["inference.provider"] || "cpu_builtin";
      if (iprov === "switchyard") iprov = "switchgear";
      if ($("setInferProvider")) $("setInferProvider").value = iprov;
      setV("setInferEmbedModel", "inference.embed_model");
      setV("setInferRerankModel", "inference.rerank_model");
      setV("setInferApiBase", "inference.api_base");
      setV("setInferTimeout", "inference.timeout_secs");

      setV("setRetGrace", "retention.ephemeral_grace_hours");
      setV("setRetYears", "retention.inactive_years");
      setV("setRetRawDays", "retention.raw_days");
      if ($("setDreamEnabled") && s["dream.enabled"] != null) $("setDreamEnabled").checked = !!s["dream.enabled"];
      if ($("setDreamAuditEnabled") && s["dream.collision_audit_enabled"] != null) $("setDreamAuditEnabled").checked = !!s["dream.collision_audit_enabled"];
      if ($("setDreamWriteMode") && s["dream.project_write_mode"] != null) $("setDreamWriteMode").value = s["dream.project_write_mode"];
      if ($("setDreamSandboxBackend") && s["dream.sandbox_backend"] != null) $("setDreamSandboxBackend").value = s["dream.sandbox_backend"];
      if ($("setDreamMaxConsolidations") && s["dream.max_consolidations_per_run"] != null) $("setDreamMaxConsolidations").value = s["dream.max_consolidations_per_run"];

      var prov = s["sleep.provider"] || "cpu_default";
      if (prov === "switchyard") prov = "switchgear";
      if ($("setSleepProvider")) $("setSleepProvider").value = prov;
      updateSleepProviderVisibility(prov);
      var preset = SLEEP_PRESETS[prov] || SLEEP_PRESETS.switchgear;
      setSleepDatalist(preset.models);
      if ($("setSleepModel") && s["sleep.model"] != null) $("setSleepModel").value = s["sleep.model"];
      if ($("setSleepApiBase")) $("setSleepApiBase").value = s["sleep.api_base"] != null ? s["sleep.api_base"] : preset.base;
      if ($("setSleepApiKey")) $("setSleepApiKey").value = "";
      if ($("setSleepMaxItems") && s["sleep.max_items_per_run"] != null) $("setSleepMaxItems").value = s["sleep.max_items_per_run"];
      if ($("sleepKeyHint")) {
        if (s["sleep.api_key_set"]) {
          $("sleepKeyHint").textContent = s["sleep.api_key_hint"]
            ? ("Key saved \u2713 (" + s["sleep.api_key_hint"] + ")")
            : "Key saved \u2713";
        } else {
          $("sleepKeyHint").textContent = (prov === "switchgear" || prov === "openai_compatible")
            ? "Optional for local endpoints (or set env:VAR)."
            : "Required for cloud APIs (enter key or env:OPENAI_API_KEY / etc).";
        }
      }
    });
  }

  function scheduleLiveBrainRefresh(ev) {
    if (state.retrace && state.retrace.isPlaying && state.retrace.isPlaying()) {
      state.pendingBrainRefresh = true;
      if (ev) state.pendingBrainRefreshEv = ev;
      return;
    }
    if (ev) state.pendingBrainRefreshEv = ev;
    if (state.refreshDebounceTimer) clearTimeout(state.refreshDebounceTimer);
    state.refreshDebounceTimer = setTimeout(function () {
      state.refreshDebounceTimer = null;
      var lastEv = state.pendingBrainRefreshEv;
      state.pendingBrainRefreshEv = null;
      state.pendingBrainRefresh = false;
      loadBrain(state.filters.priv, { preserveCamera: true }).then(function () {
        if (lastEv && lastEv.item_id != null && state.brain) {
          if (lastEv.type === "memory_quarantined" && state.brain.lockInNode) {
            state.brain.lockInNode(lastEv.item_id, false);
          } else if (state.brain.fireNodes) {
            state.brain.fireNodes([lastEv.item_id], "#38bdf8");
            if (state.brain.lockInNode) state.brain.lockInNode(lastEv.item_id, true);
          }
          if (lastEv.type === "memory_created" && lastEv.title) {
            setFiringStatus("New Memory: " + String(lastEv.title).slice(0, 44), "active");
            scheduleIdleStatusReset(5000);
          }
        }
      });
    }, 250);
  }

  function startLiveSyncPoll() {
    if (state.liveSyncTimer) clearInterval(state.liveSyncTimer);
    state.liveSyncTimer = setInterval(function () {
      if (document.visibilityState === "hidden") return;
      var base = state.data && state.data.baseUrl;
      if (!base) return;
      if (state.retrace && state.retrace.isPlaying && state.retrace.isPlaying()) return;
      if (!FG.api.getStats) return;
      FG.api.getStats(base).then(function (st) {
        if (!st || st.items == null) return;
        var prevSt = (state.data && state.data.stats) || {};
        var prevItems = prevSt.items != null ? prevSt.items : (state.data.items ? state.data.items.length : 0);
        var prevLinks = prevSt.links != null ? prevSt.links : (state.data.edges ? state.data.edges.length : 0);
        if (st.items !== prevItems || st.links !== prevLinks) {
          scheduleLiveBrainRefresh(null);
        }
      });
    }, 5000);
  }

  function loadBrain(includePrivate, opts) {
    return FG.api.load({ includePrivate: !!includePrivate, asOf: state.filters.asOf }).then(function (data) {
      state.data = data;
      if (state.refreshDreamProposals) state.refreshDreamProposals();
      var suffix = state.filters.asOf ? (" · " + new Date(state.filters.asOf * 1000).toISOString().slice(0, 10)) : "";
      var srcLbl = data.source === "live" ? "Live" : "Demo";
      $("sourceBadge").textContent = srcLbl + " · " + data.items.length + suffix;
      if ($("brandStatusPill")) {
        $("brandStatusPill").setAttribute("data-tip", "Locira Brain Status|" + data.source + " · " + data.items.length + " loaded memory neurons.");
      }
      state.brain.setData(data, opts);
      applyFilters();
      updateStats();
      syncSettingsUI(data.baseUrl);
      if (data.baseUrl && !state.ws) {
        state.ws = FG.synapse.connectStream(data.baseUrl, handleTelemetryEvent, function () {
          loadBrain(state.filters.priv, { preserveCamera: true });
        });
      }
      loadTraces();
    });
  }

  function initTooltips() {
    var box = $("uiTooltip");
    if (!box) return;
    var curEl = null;
    var showTimer = null;
    var EFFECT_PREFIXES = [
      { key: "up:",      label: "↑ Higher",   cls: "tip-up" },
      { key: "down:",    label: "↓ Lower",    cls: "tip-down" },
      { key: "on:",      label: "✓ On",       cls: "tip-on" },
      { key: "off:",     label: "○ Off",      cls: "tip-off" },
      { key: "options:", label: "◆ Options",  cls: "tip-opt" },
      { key: "key:",     label: "⌨ Shortcut", cls: "tip-key" },
      { key: "tip:",     label: "★ Note",     cls: "tip-note" },
    ];

    function matchEffect(seg) {
      var trimmed = String(seg || "").trim();
      var lower = trimmed.toLowerCase();
      for (var i = 0; i < EFFECT_PREFIXES.length; i++) {
        var ep = EFFECT_PREFIXES[i];
        if (lower.indexOf(ep.key) === 0) {
          return {
            label: ep.label,
            cls: ep.cls,
            text: trimmed.slice(ep.key.length).trim(),
          };
        }
      }
      return null;
    }

    function placeTip(x, y, el) {
      var pad = 12;
      var w = box.offsetWidth || 280;
      var h = box.offsetHeight || 84;
      var rightPanel = el && el.closest ? el.closest("#settingsMenu, #opsDrawer, #memPopup") : null;
      var lx;
      if (rightPanel) {
        var rect = rightPanel.getBoundingClientRect();
        var leftSlot = Math.min(x - w - 18, rect.left - w - 12);
        lx = leftSlot >= pad ? leftSlot : (x + 14);
      } else {
        lx = x + 16;
        if (lx + w > window.innerWidth - pad) lx = x - w - 16;
      }
      var ly = y + 16;
      if (ly + h > window.innerHeight - pad) ly = Math.max(pad, y - h - 14);
      box.style.left = Math.max(pad, Math.min(window.innerWidth - w - pad, lx)) + "px";
      box.style.top = Math.max(pad, Math.min(window.innerHeight - h - pad, ly)) + "px";
    }

    function renderTipContent(raw) {
      var parts = String(raw || "").split("|").map(function (p) { return p.trim(); }).filter(Boolean);
      box.innerHTML = "";
      if (!parts.length) return false;

      var title = null;
      var bodyParts = [];
      var effects = [];

      if (parts.length === 1) {
        var e0 = matchEffect(parts[0]);
        if (e0) effects.push(e0);
        else bodyParts.push(parts[0]);
      } else {
        title = parts[0];
        for (var i = 1; i < parts.length; i++) {
          var eff = matchEffect(parts[i]);
          if (eff) effects.push(eff);
          else bodyParts.push(parts[i]);
        }
      }

      if (title) {
        var tDiv = document.createElement("div");
        tDiv.className = "tip-title";
        tDiv.textContent = title;
        box.appendChild(tDiv);
      }
      if (bodyParts.length) {
        var bDiv = document.createElement("div");
        bDiv.className = "tip-body";
        bDiv.textContent = bodyParts.join(" · ");
        box.appendChild(bDiv);
      }
      if (effects.length) {
        var effBox = document.createElement("div");
        effBox.className = "tip-effects";
        effects.forEach(function (ef) {
          var row = document.createElement("div");
          row.className = "tip-row";
          var pill = document.createElement("span");
          pill.className = "tip-pill " + ef.cls;
          pill.textContent = ef.label;
          var txt = document.createElement("span");
          txt.textContent = ef.text;
          row.appendChild(pill);
          row.appendChild(txt);
          effBox.appendChild(row);
        });
        box.appendChild(effBox);
      }
      return true;
    }

    function showTipNow(el, x, y) {
      var raw = el.getAttribute("data-tip") || "";
      if (!renderTipContent(raw)) return;
      box.classList.remove("hidden");
      placeTip(x, y, el);
    }

    function hideTip() {
      if (showTimer) { clearTimeout(showTimer); showTimer = null; }
      curEl = null;
      box.classList.add("hidden");
    }

    document.addEventListener("pointerover", function (e) {
      var el = e.target && e.target.closest ? e.target.closest("[data-tip]") : null;
      if (!el) {
        if (curEl) hideTip();
        return;
      }
      var hoverBox = $("hoverTip");
      if (hoverBox) hoverBox.classList.add("hidden");
      var wasVisible = !box.classList.contains("hidden");
      if (curEl === el && wasVisible) return;
      curEl = el;
      if (showTimer) { clearTimeout(showTimer); showTimer = null; }
      var cx = e.clientX, cy = e.clientY;
      if (wasVisible) {
        showTipNow(el, cx, cy);
      } else {
        showTimer = setTimeout(function () {
          showTimer = null;
          if (curEl === el) showTipNow(el, cx, cy);
        }, 110);
      }
    });
    document.addEventListener("pointermove", function (e) {
      if (curEl && !box.classList.contains("hidden")) {
        placeTip(e.clientX, e.clientY, curEl);
      } else if (curEl && showTimer) {
        // Update pending cursor coordinates on move before reveal
        var el = curEl;
        var cx = e.clientX, cy = e.clientY;
        clearTimeout(showTimer);
        showTimer = setTimeout(function () {
          showTimer = null;
          if (curEl === el) showTipNow(el, cx, cy);
        }, 110);
      }
    });
    document.addEventListener("pointerout", function (e) {
      if (curEl && (!e.relatedTarget || !curEl.contains(e.relatedTarget))) {
        var next = e.relatedTarget && e.relatedTarget.closest ? e.relatedTarget.closest("[data-tip]") : null;
        if (!next) hideTip();
      }
    });
    document.addEventListener("focusin", function (e) {
      var el = e.target && e.target.closest ? e.target.closest("[data-tip]") : null;
      if (!el) return;
      var r = el.getBoundingClientRect();
      curEl = el;
      showTipNow(el, r.left + r.width * 0.5, r.bottom + 4);
    });
    document.addEventListener("focusout", function () { hideTip(); });
    document.addEventListener("scroll", function () { if (!box.classList.contains("hidden")) hideTip(); }, true);
    document.addEventListener("pointerdown", function () { hideTip(); });
  }

  function showCanvasTip(title, subtitle, x, y) {
    var tip = $("hoverTip");
    if (!tip) return;
    tip.innerHTML = "";
    var tEl = document.createElement("div");
    tEl.style.fontWeight = "700";
    tEl.style.color = "#38bdf8";
    tEl.textContent = title;
    tip.appendChild(tEl);
    if (subtitle) {
      var sEl = document.createElement("div");
      sEl.style.color = "#cbd5e1";
      sEl.style.marginTop = "2px";
      sEl.textContent = subtitle;
      tip.appendChild(sEl);
    }
    var lx = Math.min(window.innerWidth - 290, x + 14);
    var ly = Math.min(window.innerHeight - 90, y + 14);
    tip.style.left = Math.max(10, lx) + "px";
    tip.style.top = Math.max(10, ly) + "px";
    tip.classList.remove("hidden");
  }

  function boot() {
    initTooltips();
    var brain = new FG.scene.BrainAtlas($("universeCanvas"), {
      onHover: function (node, x, y) {
        var tip = $("hoverTip");
        if (!node || !node.item) { tip.classList.add("hidden"); return; }
        var regInfo = (FG.REGIONS && FG.REGIONS[node.item.brain_region]) || { label: node.item.brain_region };
        var title = node.item.sensitivity === "secret" ? "[secret]" : (node.item.title || ("Memory #" + node.item.id));
        var sub = regInfo.label + " · " + node.item.kind + " · Trust " + Math.round((node.item.trust_score || 1) * 100) + "% (Click to inspect)";
        showCanvasTip(title, sub, x, y);
      },
      onHoverTeam: function (spec, x, y) {
        if (!spec) { $("hoverTip").classList.add("hidden"); return; }
        showCanvasTip(spec.role + " (" + spec.sub + ")", spec.desc, x, y);
      },
      onSelect: function (node) {
        if (state.brain && state.brain.fireMemoryBolt && node && node.item) {
          state.brain.fireMemoryBolt(node.item.id, "#38bdf8");
          setFiringStatus("Memory Firing", "active");
          scheduleIdleStatusReset(5000);
        }
        renderPopup(node);
      },
      onFiringIdle: function () {
        if (idleResetTimer) {
          clearTimeout(idleResetTimer);
          idleResetTimer = null;
        }
        if (!(state.retrace && state.retrace.isPlaying && state.retrace.isPlaying())) {
          setFiringStatus("Brain Idle", "idle");
          if ($("btnClearFocus")) $("btnClearFocus").classList.add("hidden");
        }
      },
      onZoomChange: function () { syncNavbarZoom(); },
    });
    state.brain = brain;
    brain.setSettings(state.settings);
    syncNavbarZoom();

    if (FG.retrace && brain.setRetraceController) {
      state.retrace = FG.retrace.create(brain, {
        getBaseUrl: function () { return state.data ? state.data.baseUrl : ""; },
        onStateChange: function () {
          syncRetraceControls();
          renderInternLegend();
          if ($("retraceDrawer") && !$("retraceDrawer").classList.contains("hidden")) {
            renderRetraceMemories();
          }
          if (state.pendingBrainRefresh && !(state.retrace && state.retrace.isPlaying && state.retrace.isPlaying())) {
            scheduleLiveBrainRefresh(state.pendingBrainRefreshEv);
          }
        },
        onStopReached: function () {
          renderRetraceMemories();
          syncRetraceControls();
        },
        onStepTrace: function (dir) {
          if (!state.traces.length) return;
          var idx = state.traces.findIndex(function (t) { return t.recall_id === state.activeTraceId; });
          var nextIdx = idx < 0 ? 0 : (idx + dir + state.traces.length) % state.traces.length;
          selectRetraceCall(state.traces[nextIdx], true);
        },
        onLoadLatest: function (autoplay) {
          if (state.traces.length) {
            selectRetraceCall(state.traces[0], autoplay);
          } else {
            loadTraces().then(function (list) {
              if (list && list.length) selectRetraceCall(list[0], autoplay);
            });
          }
        },
      });
      brain.setRetraceController(state.retrace);
      if (state.settings.defRideSpeed != null) state.retrace.setSpeed(Number(state.settings.defRideSpeed));
      if (state.settings.defRideCam) state.retrace.setCameraMode(state.settings.defRideCam);
      if (state.settings.defRideLoop != null) state.retrace.setLoop(!!state.settings.defRideLoop);
      if (state.settings.defRideLines === false && state.retrace.getStatus().showInternLines) {
        state.retrace.toggleInternLines();
      }
      if (state.settings.defDemoRedact) {
        FG.demoMode = true;
        if ($("chkDemoMode")) $("chkDemoMode").checked = true;
      }
    }

    window.addEventListener("resize", function () { brain.resize(); });
    $("btnHome").onclick = function () {
      exitRetraceSession();
      brain.resetView();
      renderPopup(null);
    };
    $("btnResetView").onclick = function () {
      if (state.retrace) state.retrace.stop();
      brain.resetView();
      renderPopup(null);
    };
    if ($("btnClearFocus")) $("btnClearFocus").onclick = function () {
      exitRetraceSession();
    };
    window.addEventListener("keydown", function (e) {
      var tag = e.target && e.target.tagName ? e.target.tagName.toLowerCase() : "";
      var typing = tag === "input" || tag === "textarea" || tag === "select";
      if (e.key === "Escape") {
        $("searchResults").classList.add("hidden");
        if ($("brainLayersMenu")) $("brainLayersMenu").classList.add("hidden");
        if ($("logViewerModal")) {
          $("logViewerModal").classList.add("hidden");
          if (state.logModalTimer) { clearTimeout(state.logModalTimer); state.logModalTimer = null; }
        }
        if ($("brainsModal")) $("brainsModal").classList.add("hidden");
        if ($("settingsMenu")) $("settingsMenu").classList.add("hidden");
        if ($("helpModal")) $("helpModal").classList.add("hidden");
        if (state.retrace && state.retrace.hasTrace && state.retrace.hasTrace()) {
          exitRetraceSession();
        } else {
          clearSearchFocusUI();
        }
      } else if (!typing && state.retrace && state.retrace.hasTrace()) {
        if (e.key === " ") {
          e.preventDefault();
          state.retrace.togglePlay();
        } else if (e.key === "[") {
          state.retrace.setSpeed(Math.max(0.1, state.retrace.getSpeed() * 0.7));
        } else if (e.key === "]") {
          state.retrace.setSpeed(Math.min(2.5, state.retrace.getSpeed() * 1.4));
        } else if (e.key === "ArrowLeft") {
          var stL = state.retrace.getStatus();
          state.retrace.jumpToStop(Math.max(0, stL.stopIndex - 1));
        } else if (e.key === "ArrowRight") {
          var stR = state.retrace.getStatus();
          state.retrace.jumpToStop(Math.min(Math.max(0, stR.stopCount - 1), stR.stopIndex + 1));
        } else if (e.key === "r" || e.key === "R") {
          if (state.retrace.recenterViewOffset) state.retrace.recenterViewOffset();
        }
      }
    });
    $("popClose").onclick = function () { renderPopup(null); };
    function setSettingsTab(tab) {
      state.settingsTab = tab || "viewer";
      [
        ["tabSetViewer", "paneSetViewer", "viewer"],
        ["tabSetRecall", "paneSetRecall", "recall"],
        ["tabSetSleep", "paneSetSleep", "sleep"],
        ["tabSetCuriosity", "paneSetCuriosity", "curiosity"],
        ["tabSetHarnesses", "paneSetHarnesses", "harnesses"],
        ["tabSetAlerts", "paneSetAlerts", "alerts"],
        ["tabSetSystem", "paneSetSystem", "system"],
      ].forEach(function (t) {
        if ($(t[0])) $(t[0]).classList.toggle("btn-accent", t[2] === state.settingsTab);
        if ($(t[1])) $(t[1]).classList.toggle("hidden", t[2] !== state.settingsTab);
      });
      if (state.settingsTab === "harnesses" && renderHarnessesPanel) renderHarnessesPanel();
    }
    [
      ["tabSetViewer", "viewer"],
      ["tabSetRecall", "recall"],
      ["tabSetSleep", "sleep"],
      ["tabSetCuriosity", "curiosity"],
      ["tabSetHarnesses", "harnesses"],
      ["tabSetAlerts", "alerts"],
      ["tabSetSystem", "system"],
    ].forEach(function (t) {
      if ($(t[0])) $(t[0]).onclick = function () { setSettingsTab(t[1]); };
    });
    if ($("btnCloseSettings")) $("btnCloseSettings").onclick = function () { $("settingsMenu").classList.add("hidden"); };
    $("btnGear").onclick = function () {
      $("settingsMenu").classList.toggle("hidden");
      if (!$("settingsMenu").classList.contains("hidden")) {
        if ($("opsDrawer")) {
          if (state.opsPollTimer) { clearTimeout(state.opsPollTimer); state.opsPollTimer = null; }
          $("opsDrawer").classList.add("hidden");
        }
        renderPopup(null);
        setSettingsTab(state.settingsTab);
        populateHermesProfileSelect(state.savedHermesProfile);
      }
    };
    function setHelpTab(tab) {
      state.helpTab = tab || "overview";
      [
        ["tabHelpOverview", "paneHelpOverview", "overview"],
        ["tabHelpControls", "paneHelpControls", "controls"],
        ["tabHelpAttention", "paneHelpAttention", "attention"],
        ["tabHelpSleep", "paneHelpSleep", "sleep"],
        ["tabHelpLearning", "paneHelpLearning", "learning"],
        ["tabHelpHarnesses", "paneHelpHarnesses", "harnesses"],
      ].forEach(function (t) {
        if ($(t[0])) $(t[0]).classList.toggle("btn-accent", t[2] === state.helpTab);
        if ($(t[1])) $(t[1]).classList.toggle("hidden", t[2] !== state.helpTab);
      });
    }
    [
      ["tabHelpOverview", "overview"],
      ["tabHelpControls", "controls"],
      ["tabHelpAttention", "attention"],
      ["tabHelpSleep", "sleep"],
      ["tabHelpLearning", "learning"],
      ["tabHelpHarnesses", "harnesses"],
    ].forEach(function (t) {
      if ($(t[0])) $(t[0]).onclick = function () { setHelpTab(t[1]); };
    });
    function openHelpModal(tab) {
      if (!$("helpModal")) return;
      if (tab) setHelpTab(tab);
      else setHelpTab(state.helpTab);
      $("helpModal").classList.remove("hidden");
    }
    if ($("btnHelpModal")) $("btnHelpModal").onclick = function () {
      if ($("helpModal") && !$("helpModal").classList.contains("hidden")) $("helpModal").classList.add("hidden");
      else openHelpModal();
    };
    if ($("btnSettingsHelp")) $("btnSettingsHelp").onclick = function () { openHelpModal(); };
    if ($("btnCloseHelp")) $("btnCloseHelp").onclick = function () { $("helpModal").classList.add("hidden"); };
    $("btnLayout").onclick = function () {
      var next = brain.getLayoutMode() === "brain" ? "semantic" : "brain";
      brain.setLayoutMode(next);
      $("btnLayout").textContent = next === "brain" ? "Brain Atlas" : "Semantic 3D";
    };

    $("fRegion").onchange = function (e) {
      state.filters.region = e.target.value;
      brain.focusRegion(e.target.value === "all" ? null : e.target.value);
      applyFilters();
    };
    $("fType").onchange = function (e) { state.filters.type = e.target.value; applyFilters(); };
    $("fPrivate").onchange = function (e) { state.filters.priv = e.target.checked; loadBrain(state.filters.priv); };

    $("searchBox").addEventListener("keydown", function (e) {
      var q = e.target.value.trim();
      if (e.key === "Enter" && q) {
        if (state.data && state.data.baseUrl) {
          FG.api.recall(state.data.baseUrl, q);
        } else {
          runDemoTrace(q);
        }
        $("searchResults").classList.add("hidden");
      }
    });

    $("searchBox").oninput = function (e) {
      var q = e.target.value.trim().toLowerCase();
      var box = $("searchResults");
      box.innerHTML = "";
      if (!q) {
        box.classList.add("hidden");
        if (brain.isSearchFrozen && brain.isSearchFrozen()) clearSearchFocusUI();
        return;
      }
      var matches = brain.getAllNodes().filter(function (n) {
        return n.visible && n.item && n.item.sensitivity !== "secret" &&
          ((n.item.title || "").toLowerCase().includes(q) || (n.item.text || "").toLowerCase().includes(q));
      }).slice(0, 10);
      if (!matches.length) { box.classList.add("hidden"); return; }
      matches.forEach(function (n) {
        var btn = document.createElement("button");
        btn.className = "sr-item";
        btn.innerHTML = "<span>" + n.item.title + '</span><span class="sr-sub">' + n.item.brain_region + "</span>";
        btn.onclick = function () { brain.flyTo(n); renderPopup(n); box.classList.add("hidden"); };
        box.appendChild(btn);
      });
      box.classList.remove("hidden");
    };

    function patchStore(patch) {
      if (state.data && state.data.baseUrl) {
        $("storeSetStatus").textContent = "Saving new default…";
        FG.api.saveSettings(state.data.baseUrl, patch).then(function (res) {
          if (!res) {
            $("storeSetStatus").textContent = "Error saving setting";
            return;
          }
          if (patch && patch["media.link_threshold"] != null) {
            var added = Number(res._links_created || 0);
            var pruned = Number(res._links_pruned || 0);
            $("storeSetStatus").textContent = "Saved default · Links updated: +" + added + " / -" + pruned;
            loadBrain(state.filters.priv);
          } else {
            $("storeSetStatus").textContent = "Saved as new default ✓";
          }
        });
      }
    }

    $("setAutoRotate").onchange = function (e) { state.settings.autoRotate = e.target.checked; saveSettingsLocal(); };
    $("setRotateSpeed").oninput = function (e) { state.settings.rotateSpeed = Number(e.target.value); $("valRotateSpeed").textContent = Number(e.target.value).toFixed(2); saveSettingsLocal(); };
    $("setShowLabels").onchange = function (e) { state.settings.showLabels = e.target.checked; saveSettingsLocal(); };
    if ($("setShowTeam")) $("setShowTeam").onchange = function (e) { state.settings.showTeam = e.target.checked; saveSettingsLocal(); };
    $("setShowEdges").onchange = function (e) { state.settings.showEdges = e.target.checked; saveSettingsLocal(); };
    $("setShowCortex").onchange = function (e) { state.settings.showCortex = e.target.checked; saveSettingsLocal(); };

    if ($("setDefRideSpeed")) {
      $("setDefRideSpeed").oninput = function (e) {
        var spd = Number(e.target.value);
        if ($("valDefRideSpeed")) $("valDefRideSpeed").textContent = spd.toFixed(2);
        state.settings.defRideSpeed = spd;
        saveSettingsLocal();
        if (state.retrace) state.retrace.setSpeed(spd);
      };
    }
    if ($("setDefRideCam")) {
      $("setDefRideCam").onchange = function (e) {
        state.settings.defRideCam = e.target.value;
        saveSettingsLocal();
        if (state.retrace) state.retrace.setCameraMode(e.target.value);
      };
    }
    if ($("setDefRideLines")) {
      $("setDefRideLines").onchange = function (e) {
        state.settings.defRideLines = !!e.target.checked;
        saveSettingsLocal();
        if (state.retrace && state.retrace.getStatus().showInternLines !== !!e.target.checked) {
          state.retrace.toggleInternLines();
          syncRetraceControls();
        }
      };
    }
    if ($("setDefRideLoop")) {
      $("setDefRideLoop").onchange = function (e) {
        state.settings.defRideLoop = !!e.target.checked;
        saveSettingsLocal();
        if (state.retrace) state.retrace.setLoop(!!e.target.checked);
      };
    }
    if ($("setDefDemoRedact")) {
      $("setDefDemoRedact").onchange = function (e) {
        state.settings.defDemoRedact = !!e.target.checked;
        FG.demoMode = !!e.target.checked;
        if ($("chkDemoMode")) $("chkDemoMode").checked = FG.demoMode;
        saveSettingsLocal();
        if ($("opsDrawer") && !$("opsDrawer").classList.contains("hidden")) renderOpsDrawer();
      };
    }

    [
      ["setIntPerm", "valIntPerm", "interns.permanent"],
      ["setIntVis", "valIntVis", "interns.visual"],
      ["setIntArch", "valIntArch", "interns.archivist"],
      ["setIntAssoc", "valIntAssoc", "interns.associator"],
      ["setIntConn", "valIntConn", "interns.connector"],
      ["setIntHist", "valIntHist", "interns.historian"],
      ["setIntAud", "valIntAud", "interns.auditor"],
      ["setAlphaConv", "valAlphaConv", "recall.alpha_conv"],
      ["setBetaSpread", "valBetaSpread", "recall.beta_spread"],
      ["setMmrLambda", "valMmrLambda", "recall.mmr_lambda"],
      ["setMinRerank", "valMinRerank", "recall.min_rerank_score"],
      ["setNearDup", "valNearDup", "media.near_dup"],
      ["setLinkThresh", "valLinkThresh", "media.link_threshold"],
      ["setMediaSalience", "valMediaSalience", "media.salience_threshold"],
      ["setFacesThreshold", "valFacesThresh", "faces.threshold"],
      ["setSleepTemp", "valSleepTemp", "sleep.temperature"],
      ["setCuriosityScoreCap", "valCuriosityScoreCap", "curiosity.score_cap"],
      ["setCuriosityMinSalience", "valCuriosityMinSal", "curiosity.min_salience"],
      ["setCuriosityInitTrust", "valCuriosityInitTrust", "curiosity.initial_research_trust"],
      ["setAttThresh", "valAttThresh", "attention.threshold"],
      ["setAmbSalience", "valAmbSalience", "ambient.min_salience"],
      ["setMaxFailRatio", "valMaxFailRatio", "mastery.max_failure_ratio"],
      ["setRsiMaxDrop", "valRsiMaxDrop", "rsi.max_heldout_drop", 3],
      ["setValueMinScore", "valValueMinScore", "value.min_score"],
    ].forEach(function (tuple) {
      if (!$(tuple[0])) return;
      var digits = tuple[3] || 2;
      $(tuple[0]).oninput = function (e) { if (tuple[1] && $(tuple[1])) $(tuple[1]).textContent = Number(e.target.value).toFixed(digits); };
      $(tuple[0]).onchange = function (e) { var p = {}; p[tuple[2]] = Number(e.target.value); patchStore(p); };
    });

    [
      ["setMinSucc", "mastery.min_successes"],
      ["setMinSess", "mastery.min_distinct_sessions"],
      ["setMinTrust", "mastery.min_trust"],
      ["setQuarThresh", "mastery.quarantine_threshold"],
      ["setRerankTopN", "recall.rerank_top_n"],
      ["setTokenBudget", "recall.default_token_budget"],
      ["setMaxPlaybooks", "recall.max_playbooks_packed"],
      ["setMediaSameEvent", "media.same_event_s"],
      ["setSleepMaxItems", "sleep.max_items_per_run"],
      ["setSleepTimeout", "sleep.timeout_secs"],
      ["setSleepWinStart", "sleep.window_start"],
      ["setSleepWinEnd", "sleep.window_end"],
      ["setCuriosityMaxHop", "curiosity.max_hop_depth"],
      ["setCuriosityMaxStubEdges", "curiosity.max_edges_for_stub"],
      ["setAttQuietStart", "attention.quiet_start"],
      ["setAttQuietEnd", "attention.quiet_end"],
      ["setAttTickSecs", "attention.tick_secs"],
      ["setAttCadence", "attention.cadence_hours"],
      ["setAttMaxAttempts", "attention.max_attempts"],
      ["setAttTimeoutSecs", "attention.dispatch_timeout_secs"],
      ["setAttMaxPerTick", "attention.max_per_tick"],
      ["setAttMaxConcurrent", "attention.max_concurrent"],
      ["setAttIdleMaxConcurrent", "attention.idle_max_concurrent"],
      ["setProjStallDays", "projects.stall_days"],
      ["setAmbPoll", "ambient.poll_secs"],
      ["setRsiLatency", "rsi.latency_budget_ms"],
      ["setInferTimeout", "inference.timeout_secs"],
      ["setRetGrace", "retention.ephemeral_grace_hours"],
      ["setRetYears", "retention.inactive_years"],
      ["setRetRawDays", "retention.raw_days"],
    ].forEach(function (pair) {
      if (!$(pair[0])) return;
      $(pair[0]).onchange = function (e) { var p = {}; p[pair[1]] = Number(e.target.value); patchStore(p); };
    });

    [
      ["setMediaVad", "media.vad_enabled"],
      ["setFacesAutoLink", "faces.auto_link"],
      ["setCuriosityIdleOnly", "curiosity.idle_only"],
      ["setCuriosityDreamInSleep", "curiosity.dream_in_sleep"],
      ["setAttEnabled", "attention.enabled"],
      ["setAttHermesDesktop", "attention.hermes_desktop"],
      ["setAttHermesYolo", "attention.hermes_yolo"],
      ["setAttIgnoreQuiet", "attention.ignore_quiet_hours"],
      ["setAttDesktopNotify", "attention.desktop_notify"],
      ["setAmbEnabled", "ambient.enabled"],
      ["setAmbExtractLessons", "ambient.auto_extract_lessons"],
      ["setAmbExtractPokes", "ambient.auto_extract_pokes"],
      ["setAmbExtractSim", "ambient.auto_extract_sim"],
      ["setRsiEnabled", "rsi.enabled"],
      ["setRsiAutoSleep", "rsi.auto_tune_recall_in_sleep"],
      ["setRsiAutoApply", "rsi.auto_apply_cpu_weights"],
      ["setRsiPromptEvo", "rsi.allow_prompt_evolution"],
      ["setRsiVerifierSynth", "rsi.allow_verifier_synthesis"],
    ].forEach(function (pair) {
      if (!$(pair[0])) return;
      $(pair[0]).onchange = function (e) { var p = {}; p[pair[1]] = !!e.target.checked; patchStore(p); };
    });

    [
      ["setRecallDepth", "recall.default_depth"],
      ["setCuriosityAutonomy", "curiosity.autonomy"],
      ["setSleepModel", "sleep.model"],
      ["setSleepApiBase", "sleep.api_base"],
      ["setAttExecutor", "attention.executor"],
      ["setAttHermesProfile", "attention.hermes_profile"],
      ["setAttHermesSessionMode", "attention.hermes_session_mode"],
      ["setAttBin", "attention.executor_bin"],
      ["setAttModel", "attention.executor_model"],
      ["setAttArgs", "attention.executor_args"],
      ["setAttAutonomy", "attention.default_autonomy"],
      ["setAttNotifyCmd", "attention.notify_cmd"],
      ["setAttWebhook", "attention.webhook_url"],
      ["setAttCmd", "attention.executor_cmd"],
      ["setInferProvider", "inference.provider"],
      ["setInferEmbedModel", "inference.embed_model"],
      ["setInferRerankModel", "inference.rerank_model"],
      ["setInferApiBase", "inference.api_base"],
    ].forEach(function (pair) {
      if (!$(pair[0])) return;
      $(pair[0]).onchange = function (e) {
        var val = e.target.value != null ? String(e.target.value).trim() : "";
        if (pair[1] === "attention.hermes_profile") state.savedHermesProfile = val;
        var p = {}; p[pair[1]] = val; patchStore(p);
        if (pair[1] === "attention.executor" && state.settingsTab === "harnesses") renderHarnessesPanel();
      };
    });

    if ($("btnSaveGlobalDefault")) {
      $("btnSaveGlobalDefault").onclick = function () {
        saveSettingsLocal();
        if (!state.data || !state.data.baseUrl) {
          $("storeSetStatus").textContent = "Viewer defaults saved locally ✓";
          return;
        }
        $("storeSetStatus").textContent = "Saving all settings as global default…";
        FG.api.saveSettingsAsDefault(state.data.baseUrl).then(function (r) {
          if (!r || r.error) {
            $("storeSetStatus").textContent = "Failed to save global default";
            return;
          }
          $("storeSetStatus").textContent = "All settings saved to ~/.locira/config.toml as global default ✓";
        });
      };
    }

    if ($("btnResetDefaults")) {
      $("btnResetDefaults").onclick = function () {
        if (!window.confirm("Reset all Locira settings in this project and ~/.locira/config.toml back to factory defaults?")) {
          return;
        }
        localStorage.removeItem(SETTINGS_KEY);
        state.settings = {
          autoRotate: true, rotateSpeed: 0.08, showLabels: true, showTeam: true,
          showEdges: true, showCortex: true, defRideSpeed: 0.5, defRideCam: "ride",
          defRideLines: true, defRideLoop: false, defDemoRedact: false,
        };
        saveSettingsLocal();
        if (!state.data || !state.data.baseUrl) {
          syncSettingsUI("");
          return;
        }
        $("storeSetStatus").textContent = "Resetting all settings to factory defaults…";
        FG.api.resetSettingsDefaults(state.data.baseUrl).then(function (r) {
          if (!r || r.error) {
            $("storeSetStatus").textContent = "Failed to reset defaults";
            return;
          }
          $("storeSetStatus").textContent = "Restored factory defaults in project and ~/.locira/config.toml ✓";
          syncSettingsUI(state.data.baseUrl);
          loadBrain(state.filters.priv);
        });
      };
    }

    if ($("btnBackupBrain")) {
      $("btnBackupBrain").onclick = function () {
        if (!state.data || !state.data.baseUrl) {
          $("storeSetStatus").textContent = "Demo mode — start the live Locira server to download a backup.";
          return;
        }
        var btn = $("btnBackupBrain");
        btn.disabled = true;
        $("storeSetStatus").textContent = "Creating full verified backup archive…";
        FG.api.exportBackup(state.data.baseUrl, state.settings).then(function (res) {
          btn.disabled = false;
          if (!res || res.error || !res.blob) {
            $("storeSetStatus").textContent = "Backup failed: " + ((res && res.error) || "unknown error");
            return;
          }
          var url = URL.createObjectURL(res.blob);
          var a = document.createElement("a");
          a.href = url;
          a.download = res.filename || "locira-backup.tar.gz";
          document.body.appendChild(a);
          a.click();
          setTimeout(function () {
            URL.revokeObjectURL(url);
            if (a.parentNode) a.parentNode.removeChild(a);
          }, 1000);
          $("storeSetStatus").textContent = "Full backup downloaded: " + (res.filename || "locira-backup.tar.gz") + " ✓";
          setFiringStatus("Full Backup Saved ✓", "active");
        });
      };
    }

    if ($("btnRestoreBrain") && $("restoreBackupInput")) {
      $("btnRestoreBrain").onclick = function () {
        $("restoreBackupInput").value = "";
        $("restoreBackupInput").click();
      };
      $("restoreBackupInput").onchange = function (e) {
        var file = e.target && e.target.files && e.target.files[0];
        if (!file) return;
        if (!state.data || !state.data.baseUrl) {
          $("storeSetStatus").textContent = "Demo mode — start the live Locira server to restore a backup.";
          return;
        }
        if (!window.confirm("Restore brain memories, media, and all settings from '" + file.name + "'?\n\nAn automatic pre-restore safety backup will be saved under ~/.locira/backups/ first.")) {
          return;
        }
        var btn = $("btnRestoreBrain");
        btn.disabled = true;
        $("storeSetStatus").textContent = "Verifying archive checksums & restoring brain…";
        FG.api.restoreBackup(state.data.baseUrl, file).then(function (rep) {
          btn.disabled = false;
          if (!rep || rep.error) {
            $("storeSetStatus").textContent = "Restore failed: " + ((rep && rep.error) || "invalid backup");
            return;
          }
          if (rep.viewer_settings && typeof rep.viewer_settings === "object") {
            state.settings = Object.assign({}, state.settings, rep.viewer_settings);
            saveSettingsLocal();
          }
          exitRetraceSession();
          var msg = "Restored " + (rep.permanent_items || 0) + " memories, " +
            (rep.links || 0) + " tracts, " + (rep.media_files || 0) + " media files & all settings ✓";
          if (rep.safety_backup_path) msg += " (safety copy saved)";
          $("storeSetStatus").textContent = msg;
          setFiringStatus("Brain & Settings Restored ✓", "active");
          syncSettingsUI(state.data.baseUrl);
          refreshBrainsList();
          loadBrain(state.filters.priv);
        });
      };
    }

    function renderHarnessesPanel() {
      var grid = $("harnessGrid");
      if (!grid) return;
      var base = state.data && state.data.baseUrl;
      if (!base) {
        grid.innerHTML = '<div class="ops-card-meta">Demo mode — start live Locira server to detect installed CLI harnesses.</div>';
        return;
      }
      grid.innerHTML = '<div class="ops-card-meta">Scanning installed harnesses…</div>';
      FG.api.listHarnesses(base).then(function (data) {
        if (!data || !Array.isArray(data.harnesses)) {
          grid.innerHTML = '<div class="ops-card-meta">Failed to load harnesses.</div>';
          return;
        }
        state.harnessesData = data;
        if (Array.isArray(data.hermes_profiles)) {
          state.hermesProfiles = data.hermes_profiles;
          populateHermesProfileSelect(state.savedHermesProfile);
        }
        grid.innerHTML = "";
        data.harnesses.forEach(function (h) {
          var card = document.createElement("div");
          card.className = "harness-card" + (h.active ? " active" : "");

          var head = document.createElement("div");
          head.className = "harness-head";
          var title = document.createElement("span");
          title.textContent = h.name + " (" + h.id + ")";
          var badge = document.createElement("span");
          badge.className = "harness-badge " + (h.installed ? "ready" : "missing");
          badge.textContent = h.installed ? "✓ Ready" : (h.kind === "cli" ? "○ Not found" : "○ Unset");
          head.appendChild(title);
          head.appendChild(badge);
          card.appendChild(head);

          var meta = document.createElement("div");
          meta.className = "harness-meta";
          meta.textContent = (h.resolved_bin || h.default_bin || "(requires URL / cmd)") +
            (h.ambient_dir_exists ? " · sessions found" : "");
          card.appendChild(meta);

          var acts = document.createElement("div");
          acts.className = "harness-acts";
          var bUse = document.createElement("button");
          bUse.type = "button";
          bUse.className = "btn btn-sm" + (h.active ? " btn-accent" : "");
          bUse.textContent = h.active ? "Active ✓" : "Use Executor";
          bUse.setAttribute("data-tip", "Select Active Harness|Sets " + h.name + " as your saved Executor Agent for proactive dispatches.");
          bUse.onclick = function () {
            if ($("setAttExecutor")) $("setAttExecutor").value = h.id;
            patchStore({ "attention.executor": h.id });
            renderHarnessesPanel();
          };
          acts.appendChild(bUse);

          if (h.ambient_supported) {
            var lbl = document.createElement("label");
            lbl.style.cssText = "font-size:11px;display:inline-flex;align-items:center;gap:4px;color:var(--muted);cursor:pointer;";
            lbl.setAttribute("data-tip", "Watch Session Transcripts|Toggles background transcript reading for " + h.name + ".|on:Captures lessons, reminders, and failure warnings automatically.|off:Ignores session logs from " + h.name + ".");
            var cb = document.createElement("input");
            cb.type = "checkbox";
            cb.checked = !!h.ambient_enabled;
            cb.onchange = function () {
              var next = (state.harnessesData.harnesses || [])
                .filter(function (x) {
                  return x.ambient_supported && (x.id === h.id ? cb.checked : x.ambient_enabled);
                })
                .map(function (x) { return x.id; });
              patchStore({ "ambient.sources": next });
              h.ambient_enabled = cb.checked;
            };
            lbl.appendChild(cb);
            lbl.appendChild(document.createTextNode("Watch Sessions"));
            acts.appendChild(lbl);
          }

          card.appendChild(acts);
          grid.appendChild(card);
        });
      });
    }
    if ($("btnRefreshHarnesses")) $("btnRefreshHarnesses").onclick = function () { renderHarnessesPanel(); };
    if ($("btnCopyMcpSnippet")) {
      $("btnCopyMcpSnippet").onclick = function () {
        var box = $("attTestStatus");
        var activeId = $("setAttExecutor") ? $("setAttExecutor").value : "hermes";
        var hList = (state.harnessesData && state.harnessesData.harnesses) || [];
        var found = hList.find(function (x) { return x.id === activeId; }) || hList[0];
        var snip = found ? found.mcp_snippet : "locira mcp";
        if (navigator.clipboard && navigator.clipboard.writeText) {
          navigator.clipboard.writeText(snip).then(function () {
            if (box) box.textContent = "Copied MCP config for " + (found ? found.id : activeId) + ":\n" + snip;
          }).catch(function () {
            if (box) box.textContent = "MCP snippet (" + (found ? found.id : activeId) + "):\n" + snip;
          });
        } else if (box) {
          box.textContent = "MCP snippet (" + (found ? found.id : activeId) + "):\n" + snip;
        }
      };
    }

    function runAttentionTest(mode) {
      var box = mode === "notify" ? ($("attNotifyStatus") || $("attTestStatus")) : $("attTestStatus");
      if (!state.data || !state.data.baseUrl) {
        if (box) box.textContent = "Demo mode — start live Locira server to test notifications or executors.";
        return;
      }
      if (box) box.textContent = "Testing (" + mode + ")…";
      FG.api.testAttention(state.data.baseUrl, mode).then(function (r) {
        if (!r) { if (box) box.textContent = "Test request failed."; return; }
        if (mode === "notify") {
          if (box) box.textContent = r.ok ? (r.message || "Notification sent ✓") : ("Notify error: " + (r.error || "failed"));
          if (r.ok) setFiringStatus("Test Notification Sent ✓", "active");
          return;
        }
        if (mode === "live" && r.dispatch_result) {
          var dr = r.dispatch_result;
          var txt = (dr.launched ? "Launched ✓ " : "Failed ✗ ") + (dr.command_preview || "");
          if (dr.output_excerpt) txt += "\nOutput: " + dr.output_excerpt;
          if (dr.error) txt += "\nError: " + dr.error;
          if (box) box.textContent = txt;
          return;
        }
        if (mode === "live" && !r.ok) {
          if (box) box.textContent = r.error || "Live test failed.";
          return;
        }
        var lines = [
          "Executor: " + (r.executor || "none") +
            (r.hermes_profile ? (" · profile=" + r.hermes_profile) : "") +
            (r.hermes_desktop ? " · Hermes Desktop Streaming=ON" : "") +
            (r.hermes_yolo ? " · YOLO=ON (--yolo)" : " · YOLO=OFF") +
            " · Desktop Notifications=" + (r.desktop_notify ? "ON" : "OFF"),
          "Command: " + (r.command_preview || "(none)"),
        ];
        if (r.binary_resolved) {
          lines.push("Binary: " + r.binary_resolved + (r.binary_exists ? " ✓" : " ✗ NOT FOUND"));
        }
        if (r.error) lines.push("Error: " + r.error);
        if (box) box.textContent = lines.join("\n");
      });
    }
    if ($("btnTestNotify")) $("btnTestNotify").onclick = function () { runAttentionTest("notify"); };
    if ($("btnTestExecDry")) $("btnTestExecDry").onclick = function () { runAttentionTest("dry_run"); };
    if ($("btnTestExecLive")) $("btnTestExecLive").onclick = function () { runAttentionTest("live"); };
    if ($("btnOpenHermesDesktop")) {
      $("btnOpenHermesDesktop").onclick = function () {
        var box = $("attTestStatus");
        if (!state.data || !state.data.baseUrl) {
          if (box) box.textContent = "Demo mode — start the live Locira server to open Hermes Desktop.";
          return;
        }
        if (box) box.textContent = "Opening Hermes Desktop App…";
        FG.api.openHermesDesktop(state.data.baseUrl).then(function (r) {
          if (box) box.textContent = (r && (r.message || r.error)) || "Unable to open Hermes Desktop.";
        });
      };
    }
    if ($("btnProcessAttentionNow")) {
      $("btnProcessAttentionNow").onclick = function () {
        var box = $("attNotifyStatus");
        if (!state.data || !state.data.baseUrl) {
          if (box) box.textContent = "Demo mode — start the live Locira server to process pokes.";
          return;
        }
        if (box) box.textContent = "Starting Attention Queue processing…";
        FG.api.processAttentionQueue(state.data.baseUrl, { ignore_quiet_hours: true }).then(function (r) {
          if (box) box.textContent = (r && (r.message || r.error)) || "Failed to start Attention processing.";
        });
      };
    }

    if ($("setCuriosityEnabled")) {
      $("setCuriosityEnabled").onchange = function (e) { patchStore({ "curiosity.enabled": !!e.target.checked }); };
    }
    if ($("setCuriosityProactivity")) {
      $("setCuriosityProactivity").oninput = function (e) {
        var pv = Number(e.target.value);
        if ($("valCuriosityProactivity")) $("valCuriosityProactivity").textContent = pv.toFixed(2);
        if ($("valCuriosityBand")) {
          $("valCuriosityBand").textContent = pv <= 0 ? "silent" : (pv <= 0.35 ? "digest" : (pv <= 0.70 ? "selective" : "eager"));
        }
      };
      $("setCuriosityProactivity").onchange = function (e) { patchStore({ "curiosity.proactivity": Number(e.target.value) }); };
    }
    if ($("setCuriosityMaxDay")) {
      $("setCuriosityMaxDay").onchange = function (e) { patchStore({ "curiosity.max_pokes_per_day": Number(e.target.value) }); };
    }
    if ($("setCuriosityTemperament")) {
      $("setCuriosityTemperament").onchange = function (e) { patchStore({ "curiosity.base_temperament": e.target.value }); };
    }
    if ($("setSelfModelEnabled")) {
      $("setSelfModelEnabled").onchange = function (e) { patchStore({ "curiosity.self_model_enabled": !!e.target.checked }); };
    }

    function buildSleepPatch() {
      var prov = $("setSleepProvider") ? $("setSleepProvider").value : "cpu_default";
      var modelVal = $("setSleepModel") ? $("setSleepModel").value.trim() : "";
      if (prov === "cpu_default" && !modelVal) modelVal = "cpu_default";
      var patch = {
        "sleep.provider": prov,
        "sleep.model": modelVal,
        "sleep.api_base": $("setSleepApiBase") ? $("setSleepApiBase").value.trim() : "",
      };
      var maxItems = $("setSleepMaxItems") ? Number($("setSleepMaxItems").value) : 24;
      if (maxItems > 0) patch["sleep.max_items_per_run"] = maxItems;
      if ($("setSleepTemp")) patch["sleep.temperature"] = Number($("setSleepTemp").value);
      if ($("setSleepTimeout") && Number($("setSleepTimeout").value) > 0) patch["sleep.timeout_secs"] = Number($("setSleepTimeout").value);
      var typedKey = $("setSleepApiKey") ? $("setSleepApiKey").value.trim() : "";
      if (typedKey) patch["sleep.api_key"] = typedKey;
      return patch;
    }

    function getSleepOverride() {
      var ov = {
        provider: $("setSleepProvider") ? $("setSleepProvider").value : "cpu_default",
        model: $("setSleepModel") ? $("setSleepModel").value.trim() : "",
        api_base: $("setSleepApiBase") ? $("setSleepApiBase").value.trim() : "",
      };
      var typedKey = $("setSleepApiKey") ? $("setSleepApiKey").value.trim() : "";
      if (typedKey) ov.api_key = typedKey;
      return ov;
    }

    if ($("setSleepProvider")) {
      $("setSleepProvider").onchange = function (e) {
        var prov = e.target.value;
        var preset = SLEEP_PRESETS[prov] || SLEEP_PRESETS.switchgear;
        updateSleepProviderVisibility(prov);
        setSleepDatalist(preset.models);

        var curBase = $("setSleepApiBase").value.trim();
        var isPresetBase = Object.keys(SLEEP_PRESETS).some(function (k) { return SLEEP_PRESETS[k].base === curBase; });
        if (!curBase || isPresetBase) $("setSleepApiBase").value = preset.base;

        var curModel = $("setSleepModel").value.trim();
        var isPresetModel = !curModel || curModel === "cpu_default" || Object.keys(SLEEP_PRESETS).some(function (k) { return SLEEP_PRESETS[k].model === curModel; });
        if (isPresetModel) $("setSleepModel").value = preset.model;
        if ($("setSleepModel")) $("setSleepModel").placeholder = preset.model;
        patchStore({
          "sleep.provider": prov,
          "sleep.model": $("setSleepModel") ? $("setSleepModel").value.trim() : preset.model,
          "sleep.api_base": $("setSleepApiBase") ? $("setSleepApiBase").value.trim() : preset.base,
        });
      };
    }

    if ($("btnSaveSleepModel")) {
      $("btnSaveSleepModel").onclick = function () {
        if (!state.data || !state.data.baseUrl) {
          if ($("sleepStatus")) $("sleepStatus").textContent = "Demo mode — start live server to save.";
          return;
        }
        var patch = buildSleepPatch();
        if ($("sleepStatus")) $("sleepStatus").textContent = "Saving sleep model…";
        FG.api.saveSettings(state.data.baseUrl, patch).then(function (res) {
          if (!res) {
            if ($("sleepStatus")) $("sleepStatus").textContent = "Save error.";
            return;
          }
          if ($("sleepStatus")) $("sleepStatus").textContent = "Saved: " + (res["sleep.provider"] || "") + " / " + (res["sleep.model"] || "");
          syncSettingsUI(state.data.baseUrl);
        });
      };
    }

    if ($("btnClearSleepKey")) {
      $("btnClearSleepKey").onclick = function () {
        if ($("setSleepApiKey")) $("setSleepApiKey").value = "";
        if (!state.data || !state.data.baseUrl) return;
        FG.api.saveSettings(state.data.baseUrl, { "sleep.api_key": "" }).then(function () {
          if ($("sleepStatus")) $("sleepStatus").textContent = "Cleared saved API key.";
          syncSettingsUI(state.data.baseUrl);
        });
      };
    }

    if ($("btnFetchSleepModels")) {
      $("btnFetchSleepModels").onclick = function () {
        var box = $("sleepStatus");
        if (!state.data || !state.data.baseUrl) {
          if (box) box.textContent = "Demo mode — start live server to fetch models.";
          return;
        }
        if (box) box.textContent = "Fetching models from provider…";
        FG.api.fetchSleepModels(state.data.baseUrl, getSleepOverride()).then(function (r) {
          if (!r) {
            if (box) box.textContent = "Failed to query /v1/sleep/models.";
            return;
          }
          setSleepDatalist(r.models || []);
          if ((r.models || []).length && $("setSleepModel") && !$("setSleepModel").value.trim()) {
            $("setSleepModel").value = r.models[0];
          }
          if (box) {
            box.textContent = r.ok
              ? ("Fetched " + (r.models || []).length + " models (" + r.source + ")")
              : ("Using curated presets (" + (r.error || "endpoint unreachable") + ")");
          }
        });
      };
    }

    if ($("btnTestSleepModel")) {
      $("btnTestSleepModel").onclick = function () {
        var box = $("sleepStatus");
        var btn = $("btnTestSleepModel");
        if (!state.data || !state.data.baseUrl) {
          if (box) box.textContent = "Demo mode — start live server to test.";
          return;
        }
        btn.disabled = true;
        if (box) box.textContent = "Testing sleep model connection…";
        FG.api.testSleepModel(state.data.baseUrl, getSleepOverride()).then(function (r) {
          btn.disabled = false;
          if (!r) {
            if (box) box.textContent = "Connection test failed.";
            return;
          }
          if (r.ok) {
            if (box) box.textContent = "Connected \u2713 (" + r.provider + "/" + r.model + " in " + Math.round(r.latency_ms) + "ms): " + (r.sample || "OK");
          } else {
            if (box) box.textContent = "Test failed (" + r.provider + "/" + r.model + "): " + (r.error || "unreachable");
          }
        });
      };
    }

    function invokeCuriosityCycle(opts) {
      var btnTuner = $("btnRunCuriosity");
      var btnOps = $("btnOpsInvokeCuriosity");
      var curBox = $("curiosityRunStatus");
      var opsSt = $("opsStatus");
      var seedInp = $("setCuriositySeedInput");
      var payload = Object.assign({}, opts || {});
      var usedTunerSeed = false;
      if (!payload.question && seedInp && seedInp.value.trim()) {
        payload.question = seedInp.value.trim();
        usedTunerSeed = true;
      }

      if (!state.data || !state.data.baseUrl) {
        var demoItems = (state.data && Array.isArray(state.data.items)) ? state.data.items : [];
        var demoSrc = demoItems[0] ? demoItems[0].id : null;
        var demoRel = demoItems.slice(1, 5).map(function (it) { return it.id; });
        if (state.brain && state.brain.fireCuriosityWave) {
          state.brain.fireCuriosityWave(demoSrc, demoRel, null);
        }
        setFiringStatus("Demo Curiosity Wave…", "curiosity");
        if (curBox) curBox.textContent = "Demo mode — start live Locira server to scan gaps and persist discoveries.";
        if (opsSt) opsSt.textContent = "Demo Curiosity Wave fired.";
        return;
      }

      [btnTuner, btnOps].forEach(function (b) {
        if (b) { b.disabled = true; b.textContent = "Running Curiosity…"; }
      });
      setFiringStatus("Curiosity Cycle…", "curiosity");
      if (curBox) curBox.textContent = payload.question ? ("Seeding & exploring: " + payload.question.slice(0, 48)) : "Scanning gaps, recalling context, and researching…";
      if (opsSt && state.opsTab === "discoveries") opsSt.textContent = "Running curiosity cycle…";

      FG.api.runCuriosity(state.data.baseUrl, payload).then(function (r) {
        if (btnTuner) { btnTuner.disabled = false; btnTuner.textContent = "✦ Run Curiosity Cycle Now"; }
        if (btnOps) { btnOps.disabled = false; btnOps.textContent = "✦ Invoke Curiosity Now"; }
        if (usedTunerSeed && r && seedInp) seedInp.value = "";

        if (!r) {
          if (curBox) curBox.textContent = "Curiosity run failed — check server logs.";
          setFiringStatus("Brain Idle", "idle");
          return;
        }

        var summary = "";
        if (r.mode === "empty") {
          summary = r.message || "No open curiosity gaps found — seed a question or add more memories first.";
        } else if (r.mode === "sleep_llm" && r.discovery) {
          summary = "Synthesized: " + r.discovery.title + " (score " + Number(r.discovery.discovery_score || 0).toFixed(2) + ")";
        } else if (r.mode === "executor" && r.dispatch_result) {
          var dr = r.dispatch_result;
          summary = (dr.launched ? "Dispatched via " : "Dispatch failed (") + dr.executor + (dr.launched ? "" : ")") +
            ": " + ((r.active_poke && r.active_poke.title) || "curiosity gap") +
            (dr.error ? (" · " + dr.error) : (dr.output_excerpt ? (" · " + dr.output_excerpt.slice(0, 90)) : ""));
        } else {
          var gapTitle = (r.active_poke && r.active_poke.title) || "curiosity gap";
          summary = (r.warning ? (r.warning + " · ") : "") + "Wave fired on: " + gapTitle + " (" + r.active_gap_count + " open gap(s))";
        }
        if (curBox) curBox.textContent = summary;
        if (opsSt && state.opsTab === "discoveries") opsSt.textContent = summary;
        if (r.mode === "empty") {
          setFiringStatus("Brain Idle", "idle");
          return;
        }

        var srcId = r.active_poke && r.active_poke.source_item_id != null ? r.active_poke.source_item_id : null;
        var discId = r.discovery && r.discovery.id != null ? r.discovery.id : null;
        loadBrain(state.filters.priv).then(function () {
          var neoRel = ((state.data && state.data.items) || [])
            .filter(function (it) { return it.brain_region === "neocortex" || it.brain_region === "hippocampus"; })
            .slice(0, 4)
            .map(function (it) { return it.id; });
          if (state.brain && state.brain.fireCuriosityWave) {
            state.brain.fireCuriosityWave(srcId, neoRel, discId);
          }
          if (discId != null && state.brain && state.brain.lockInNode) {
            state.brain.lockInNode(discId, true);
          }
          setFiringStatus(discId != null ? ("Discovery Ready: " + (r.discovery.title || "").slice(0, 48)) : "Curiosity Wave Fired", "curiosity");
        });
        loadTraces();
        if ($("opsDrawer") && !$("opsDrawer").classList.contains("hidden")) {
          renderOpsDrawer();
        }
      });
    }

    if ($("btnRunCuriosity")) {
      $("btnRunCuriosity").onclick = function () { invokeCuriosityCycle(); };
    }
    if ($("setCuriositySeedInput")) {
      $("setCuriositySeedInput").onkeydown = function (e) {
        if (e.key === "Enter") {
          e.preventDefault();
          invokeCuriosityCycle();
        }
      };
    }

    function startSleepLogPolling() {
      if (state.sleepLogTimer) { clearTimeout(state.sleepLogTimer); state.sleepLogTimer = null; }
      var wrap = $("sleepLogWrap");
      var box = $("sleepLogBox");
      var dot = $("sleepLogDot");
      if (wrap) wrap.classList.remove("hidden");
      if (dot) dot.classList.remove("hidden");
      var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
      if (!base) return;
      function tick() {
        FG.api.getSleepLog(base).then(function (res) {
          if (!res) return;
          if (box) {
            var nearBottom = (box.scrollHeight - box.scrollTop - box.clientHeight) < 32;
            box.textContent = res.log || "Waiting for sleep output…";
            if (nearBottom) box.scrollTop = box.scrollHeight;
          }
          if (dot) dot.classList.toggle("hidden", !res.running);
          if (res.running) {
            state.sleepLogTimer = setTimeout(tick, 1200);
          } else {
            state.sleepLogTimer = null;
          }
        });
      }
      tick();
    }

    function stopSleepLogPolling(finalFetch) {
      if (state.sleepLogTimer) { clearTimeout(state.sleepLogTimer); state.sleepLogTimer = null; }
      if ($("sleepLogDot")) $("sleepLogDot").classList.add("hidden");
      if (finalFetch) {
        var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
        var box = $("sleepLogBox");
        if (base && box) {
          FG.api.getSleepLog(base).then(function (res) {
            if (res && res.log) {
              box.textContent = res.log;
              box.scrollTop = box.scrollHeight;
            }
          });
        }
      }
    }

    if ($("btnToggleSleepLog")) {
      $("btnToggleSleepLog").onclick = function () {
        if ($("sleepLogWrap")) $("sleepLogWrap").classList.add("hidden");
        stopSleepLogPolling(false);
      };
    }
    if ($("btnExpandSleepLog")) {
      $("btnExpandSleepLog").onclick = function () {
        openLogModal({ type: "sleep", title: "Live Sleep Consolidation Log" });
      };
    }
    if ($("btnPopoutSleepLog")) {
      $("btnPopoutSleepLog").onclick = function () {
        openLogPopout({ type: "sleep", title: "Live Sleep Consolidation Log" });
      };
    }

    function formatSleepSummary(r) {
      var modelTag = r.sleep_provider ? (" (" + r.sleep_provider + "/" + (r.sleep_model || "") + ")") : "";
      var prunedTxt = (r.links_pruned && r.links_pruned > 0) ? (" / -" + r.links_pruned + " pruned") : "";
      var summary = "Done" + modelTag + ": " +
        (r.items_reclassified || 0) + " sorted into lobes · +" +
        (r.links_created || 0) + " links" + prunedTxt + " · " +
        (r.llm_items_processed || 0) + " analyzed by language model · +" +
        (r.llm_lessons_extracted || 0) + " lessons · " +
        (r.duplicates_merged || 0) + " duplicates merged · " +
        (r.lessons_graduated || 0) + " graduated";
      if (r.sleep_warning) summary += " · Warning: " + r.sleep_warning;
      return summary;
    }

    function replayAfterSleep(summary) {
      var sleepBox = $("sleepStatus");
      if (sleepBox) sleepBox.textContent = summary;
      if ($("storeSetStatus")) $("storeSetStatus").textContent = summary;
      setFiringStatus("Sleep Replay…", "sleep");

      return loadBrain(state.filters.priv).then(function () {
        var items = (state.data && state.data.items) || [];
        var edges = (state.data && state.data.edges) || [];
        var allIds = items.slice(0, 60).map(function (it) { return it.id; });
        var edgePairs = edges.slice(0, 48).map(function (e) { return [e.src, e.dst]; });
        if (allIds.length) state.brain.fireNodes(allIds.slice(0, 20), "#a855f7");
        setTimeout(function () {
          if (allIds.length > 20) state.brain.fireNodes(allIds.slice(20, 45), "#38bdf8");
          if (edgePairs.length) state.brain.fireEdges(edgePairs, "#facc15");
        }, 350);
        setTimeout(function () {
          if (allIds.length) state.brain.fireNodes(allIds, "#facc15");
          setFiringStatus("Sleep Complete", "sleep");
        }, 950);
        refreshBrainsList();
        refreshProjectsList();
      });
    }

    function runSleepAllAction(btn, idleLabel, statusEl) {
      var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
      if (!base) {
        if (statusEl) statusEl.textContent = "Demo mode — start live Locira server to run sleep.";
        return;
      }
      btn.disabled = true;
      btn.textContent = "Consolidating All…";
      setFiringStatus("Sleep All Brains…", "sleep");
      startSleepLogPolling();
      if (statusEl) statusEl.textContent = "Sleeping active Permanent Brain and all registered Project Brains…";
      if ($("storeSetStatus")) $("storeSetStatus").textContent = "Sleeping Permanent + all Project Brains…";

      FG.api.sleepAllProjects(base).then(function (r) {
        btn.disabled = false;
        btn.textContent = idleLabel;
        stopSleepLogPolling(true);
        if (!r || r.error) {
          var errTxt = "Sleep-all failed: " + ((r && r.error) || "check terminal logs");
          if (statusEl) statusEl.textContent = errTxt;
          if ($("storeSetStatus")) $("storeSetStatus").textContent = errTxt;
          setFiringStatus("Brain Idle", "idle");
          return;
        }
        var permOk = r.permanent && r.permanent.ok && r.permanent.report;
        var summary = "Slept Permanent + " + (r.projects_slept || 0) + " project brain(s)";
        if (permOk) {
          summary += " · " + formatSleepSummary(r.permanent.report);
        }
        if (statusEl && statusEl !== $("sleepStatus")) statusEl.textContent = summary;
        replayAfterSleep(summary);
      });
    }

    $("btnRunSleep").onclick = function () {
      var btn = $("btnRunSleep");
      var sleepBox = $("sleepStatus");
      if (!state.data || !state.data.baseUrl) {
        if (sleepBox) sleepBox.textContent = "Demo mode — start live Locira server to run sleep.";
        $("storeSetStatus").textContent = "Demo mode";
        return;
      }
      if (FG.api.hasSavedLayers() && !FG.api.getActiveLayers().length) {
        if (sleepBox) sleepBox.textContent = "No brains are turned ON — turn on Permanent or at least one Project Brain first.";
        $("storeSetStatus").textContent = "No brains ON";
        return;
      }
      btn.disabled = true;
      btn.textContent = "Consolidating…";
      setFiringStatus("Sleep Consolidation…", "sleep");
      startSleepLogPolling();
      if (sleepBox) sleepBox.textContent = "Running sleep consolidation across selected brain layer(s)…";
      $("storeSetStatus").textContent = "Running sleep consolidation…";

      FG.api.runSleep(state.data.baseUrl).then(function (r) {
        btn.disabled = false;
        updateSelectedSleepButtonLabel();
        stopSleepLogPolling(true);
        if (!r || r.ok === false) {
          var errMsg = (r && r.error) ? r.error : "Sleep failed — check terminal logs.";
          if (sleepBox) sleepBox.textContent = errMsg;
          $("storeSetStatus").textContent = errMsg;
          setFiringStatus("Brain Idle", "idle");
          return;
        }
        replayAfterSleep(formatSleepSummary(r));
      });
    };

    if ($("btnRunSleepAll")) {
      $("btnRunSleepAll").onclick = function () {
        runSleepAllAction($("btnRunSleepAll"), "Sleep Active Brain + All Projects", $("sleepStatus"));
      };
    }

    loadBrain(false).then(function () {
      brain.start();
      startLiveSyncPoll();
      refreshBrainsList();
      refreshProjectsList();
    });

    function refreshBrainsList() {
      var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
      if (!base) return Promise.resolve(null);
      return FG.api.listBrains(base).then(function (res) {
        if (!res || !Array.isArray(res.brains)) return null;
        state.brains = res.brains;
        state.hermesProfiles = res.hermes_profiles || [];
        populateHermesProfileSelect(state.savedHermesProfile);
        var sel = $("brainSelect");
        if (sel) {
          var cur = FG.api.getActiveBrain();
          var found = false;
          sel.innerHTML = "";
          state.brains.forEach(function (b) {
            var opt = document.createElement("option");
            opt.value = b.id;
            var cnt = b.stats ? (" (" + b.stats.items + ")") : "";
            opt.textContent = (b.name || b.id) + cnt;
            if (b.id === cur) found = true;
            sel.appendChild(opt);
          });
          if (!found && state.brains.length) {
            cur = state.brains[0].id;
            FG.api.setActiveBrain(cur);
          }
          sel.value = cur;
        }
        if ($("brainsModal") && !$("brainsModal").classList.contains("hidden")) {
          renderBrainsModal();
        }
        return res;
      });
    }

    function getSelectedLayerNames() {
      var cur = FG.api.getActiveLayers();
      var names = [];
      if (cur.indexOf("permanent") !== -1) {
        names.push("Permanent");
      }
      (state.projects || []).forEach(function (p) {
        if (cur.indexOf(p.uid) !== -1) {
          names.push(p.name || p.uid);
        }
      });
      return names;
    }

    function updateSelectedSleepButtonLabel() {
      var btn = $("btnRunSleep");
      if (!btn || btn.disabled) return;
      var names = getSelectedLayerNames();
      if (!names.length) {
        btn.textContent = "Run Sleep (No Brains ON)";
      } else {
        btn.textContent = "Run Sleep on Selected (" + names.join(" + ") + ")";
      }
    }

    function updateBrainLayersLabel() {
      var btn = $("btnBrainLayers");
      if (!btn) return;
      var cur = FG.api.getActiveLayers();
      var permOn = cur.indexOf("permanent") !== -1;
      var projsOn = (state.projects || []).filter(function (p) { return cur.indexOf(p.uid) !== -1; });
      var label;
      if (!permOn && !projsOn.length) {
        label = "Brains: None ON ▾";
      } else if (permOn && !projsOn.length) {
        label = "Brains: Permanent (" + ((state.permanentCounts && state.permanentCounts.items) || 0) + ") ▾";
      } else if (!permOn && projsOn.length === 1) {
        var sp = projsOn[0];
        label = "Brains: " + (sp.name || sp.uid) + " (" + (sp.items || 0) + ") only ▾";
      } else {
        var parts = [];
        if (permOn) parts.push("Perm");
        projsOn.forEach(function (p) { parts.push(p.name || p.uid); });
        label = "Brains: " + parts.join(" + ") + " ▾";
      }
      btn.textContent = label;
    }

    function applyActiveLayers(nextArr) {
      FG.api.setActiveLayers(nextArr);
      updateBrainLayersLabel();
      updateSelectedSleepButtonLabel();
      renderBrainLayersMenu();
      renderPopup(null);
      exitRetraceSession();
      try {
        var u = new URL(window.location.href);
        var cur = FG.api.getActiveLayers();
        if (cur.length) u.searchParams.set("layers", cur.join(","));
        else u.searchParams.set("layers", "__none__");
        u.searchParams.delete("project");
        window.history.replaceState({}, "", u.toString());
      } catch (_) {}
      return loadBrain(state.filters.priv).then(function () {
        if ($("opsDrawer") && !$("opsDrawer").classList.contains("hidden")) {
          renderOpsDrawer();
        }
        if ($("brainsModal") && !$("brainsModal").classList.contains("hidden")) {
          renderBrainsModal();
        }
      });
    }

    function renderBrainLayersMenu() {
      var menu = $("brainLayersMenu");
      if (!menu) return;
      menu.innerHTML = "";
      menu.appendChild(mkEl("div", "layers-title", "Toggle Brain Layers (View & Sleep)"));
      var cur = FG.api.getActiveLayers();
      var permOn = cur.indexOf("permanent") !== -1;

      function mkLayerRow(id, titleTxt, countVal, isOn, disabled) {
        var row = document.createElement("div");
        row.className = "layer-row";
        var lbl = document.createElement("label");
        lbl.className = "layer-toggle";
        var cb = document.createElement("input");
        cb.type = "checkbox";
        cb.checked = isOn;
        cb.disabled = !!disabled;
        cb.onchange = function () {
          var next = FG.api.getActiveLayers();
          var idx = next.indexOf(id);
          if (cb.checked && idx === -1) next.push(id);
          if (!cb.checked && idx !== -1) next.splice(idx, 1);
          applyActiveLayers(next);
        };
        var nm = mkEl("span", "layer-name", titleTxt);
        var cnt = mkEl("span", "layer-count", "(" + (countVal || 0) + ")");
        lbl.appendChild(cb);
        lbl.appendChild(nm);
        lbl.appendChild(cnt);
        row.appendChild(lbl);

        var bOnly = mkEl("button", "btn btn-sm layer-solo-btn", "Only");
        bOnly.type = "button";
        bOnly.disabled = !!disabled;
        bOnly.title = "Show and Sleep ONLY " + titleTxt;
        bOnly.onclick = function (e) {
          e.stopPropagation();
          applyActiveLayers([id]);
        };
        row.appendChild(bOnly);
        return row;
      }

      menu.appendChild(mkLayerRow("permanent", "Permanent Brain", (state.permanentCounts && state.permanentCounts.items) || 0, permOn, false));
      (state.projects || []).forEach(function (p) {
        var onDisk = p.exists_on_disk !== false;
        var label = (p.name || p.uid) + (onDisk ? "" : " [missing]");
        menu.appendChild(mkLayerRow(p.uid, label, p.items || 0, cur.indexOf(p.uid) !== -1 && onDisk, !onDisk));
      });

      var foot = document.createElement("div");
      foot.className = "layers-foot";
      var bAll = mkEl("button", "btn btn-sm", "All On");
      bAll.type = "button";
      bAll.onclick = function () {
        var all = ["permanent"];
        (state.projects || []).forEach(function (p) {
          if (p.exists_on_disk !== false) all.push(p.uid);
        });
        applyActiveLayers(all);
      };
      var bPermOnly = mkEl("button", "btn btn-sm", "Permanent Only");
      bPermOnly.type = "button";
      bPermOnly.onclick = function () { applyActiveLayers(["permanent"]); };
      var bAttach = mkEl("button", "btn btn-sm", "+ Attach Project");
      bAttach.type = "button";
      bAttach.onclick = function () {
        menu.classList.add("hidden");
        if ($("brainsModal")) {
          $("brainsModal").classList.remove("hidden");
          Promise.all([refreshBrainsList(), refreshProjectsList()]).then(renderBrainsModal);
        }
      };
      foot.appendChild(bAll);
      foot.appendChild(bPermOnly);
      foot.appendChild(bAttach);
      menu.appendChild(foot);
    }

    function refreshProjectsList() {
      var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
      if (!base) return Promise.resolve(null);
      return FG.api.listProjects(base).then(function (res) {
        if (!res || !Array.isArray(res.projects)) return null;
        state.projects = res.projects;
        state.permanentCounts = res.permanent || { items: 0, links: 0 };
        state.activeStartupProject = res.active_startup_project || null;

        var validSet = { permanent: true };
        state.projects.forEach(function (p) {
          if (p.exists_on_disk !== false) validSet[p.uid] = true;
        });

        if (!FG.api.hasSavedLayers()) {
          var initLayers = ["permanent"];
          if (state.activeStartupProject && validSet[state.activeStartupProject]) {
            initLayers.push(state.activeStartupProject);
          }
          FG.api.setActiveLayers(initLayers, { transient: true });
        } else {
          var cur = FG.api.getActiveLayers();
          var cleaned = cur.filter(function (id) { return !!validSet[id]; });
          if (FG.api.getActiveBrain().indexOf("trainer:") === 0 && state.activeStartupProject && validSet[state.activeStartupProject]) {
            if (cleaned.indexOf(state.activeStartupProject) === -1) cleaned.push(state.activeStartupProject);
          }
          if (cleaned.length !== cur.length) {
            FG.api.setActiveLayers(cleaned, { transient: FG.api.getActiveBrain().indexOf("trainer:") === 0 });
          }
        }
        updateBrainLayersLabel();
        updateSelectedSleepButtonLabel();
        renderBrainLayersMenu();
        if ($("brainsModal") && !$("brainsModal").classList.contains("hidden")) {
          renderBrainsModal();
        }
        return res;
      });
    }

    function switchBrain(id) {
      var nextId = FG.api.setActiveBrain(id);
      if ($("brainSelect")) $("brainSelect").value = nextId;
      try {
        var u = new URL(window.location.href);
        if (nextId === "core") u.searchParams.delete("brain");
        else u.searchParams.set("brain", nextId);
        u.searchParams.delete("project");
        u.searchParams.delete("layers");
        window.history.replaceState({}, "", u.toString());
      } catch (_) {}
      renderPopup(null);
      exitRetraceSession();
      return refreshProjectsList().then(function () {
        return loadBrain(state.filters.priv);
      }).then(function () {
        if ($("opsDrawer") && !$("opsDrawer").classList.contains("hidden")) {
          renderOpsDrawer();
        }
        if ($("brainsModal") && !$("brainsModal").classList.contains("hidden")) {
          renderBrainsModal();
        }
      });
    }

    function switchProject(uid) {
      if (!uid || uid === "__permanent__") return applyActiveLayers(["permanent"]);
      return applyActiveLayers([uid]);
    }

    function renderProfileCheckboxes(container, selectedSet) {
      container.innerHTML = "";
      if (!state.hermesProfiles.length) {
        container.appendChild(mkEl("span", "ops-card-meta", "No Hermes profiles detected under ~/.hermes."));
        return;
      }
      state.hermesProfiles.forEach(function (p) {
        var lbl = document.createElement("label");
        lbl.className = "brain-prof-chip";
        var cb = document.createElement("input");
        cb.type = "checkbox";
        cb.value = p.name;
        cb.checked = selectedSet ? selectedSet.has(p.name) : false;
        var span = document.createElement("span");
        span.textContent = p.name + (p.assigned_brain_id ? (" [" + p.assigned_brain_id + "]") : "");
        lbl.appendChild(cb);
        lbl.appendChild(span);
        container.appendChild(lbl);
      });
    }

    function renderBrainsModal() {
      var listEl = $("brainsList");
      var newProfsEl = $("newBrainProfiles");
      var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
      if (!listEl) return;
      listEl.innerHTML = "";
      var activeId = FG.api.getActiveBrain();

      state.brains.forEach(function (b) {
        var card = document.createElement("div");
        card.className = "brain-card" + (b.id === activeId ? " active" : "");

        var head = document.createElement("div");
        head.className = "brain-card-head";
        var title = document.createElement("div");
        title.className = "brain-card-title";
        title.appendChild(document.createTextNode(b.name || b.id));
        var badge = document.createElement("span");
        badge.className = "brain-badge" + (b.isolated ? " priv" : "");
        badge.textContent = b.isolated ? "Private Folder (Owner Only)" : "Shared Core";
        title.appendChild(badge);
        head.appendChild(title);

        var statsText = (b.stats ? (b.stats.items + " memories · " + b.stats.links + " neural tracts · " + b.stats.due_pokes + " attention alerts") : "");
        head.appendChild(mkEl("span", "ops-card-meta", statsText));
        card.appendChild(head);

        card.appendChild(mkEl("div", "brain-card-meta", "Path: " + b.path));
        var agentsTxt = (b.agents && b.agents.length) ? b.agents.join(", ") : "none connected";
        card.appendChild(mkEl("div", "brain-card-meta", "Agents: " + agentsTxt));
        if (b.description) card.appendChild(mkEl("div", "brain-card-meta", b.description));

        var acts = document.createElement("div");
        acts.className = "brain-card-actions";

        var bView = document.createElement("button");
        bView.className = "btn btn-sm" + (b.id === activeId ? " btn-accent" : "");
        bView.textContent = b.id === activeId ? "Viewing" : "View Brain";
        bView.setAttribute("data-tip", "Switch Active Brain|Loads this brain in the 3D Living Brain viewer.");
        bView.onclick = function () { switchBrain(b.id); };
        acts.appendChild(bView);

        var bAssign = document.createElement("button");
        bAssign.className = "btn btn-sm";
        bAssign.textContent = "Connect Agents";
        bAssign.setAttribute("data-tip", "Connect Hermes Profiles|Choose which Hermes profiles read from and write to this brain.");
        bAssign.onclick = function () {
          state.editingBrainId = state.editingBrainId === b.id ? null : b.id;
          renderBrainsModal();
        };
        acts.appendChild(bAssign);

        var bEnv = document.createElement("button");
        bEnv.className = "btn btn-sm";
        bEnv.textContent = "Copy Folder Variable";
        bEnv.setAttribute("data-tip", "Copy LOCIRA_HOME Variable|Copies the shell variable setting pointing scripts or harnesses at this brain.");
        bEnv.onclick = function () {
          var snippet = "LOCIRA_HOME=" + b.path;
          if (navigator.clipboard && navigator.clipboard.writeText) {
            navigator.clipboard.writeText(snippet);
          }
          if ($("brainsModalStatus")) $("brainsModalStatus").textContent = "Copied: " + snippet;
        };
        acts.appendChild(bEnv);

        if (b.id !== "core") {
          var bDel = document.createElement("button");
          bDel.className = "btn btn-sm";
          bDel.textContent = "Unregister";
          bDel.setAttribute("data-tip", "Unregister Brain|Removes this brain from the registry switcher while keeping all database files intact on disk.");
          bDel.onclick = function () {
            if (!base) return;
            FG.api.unregisterBrain(base, b.id).then(function (r) {
              if (r && r.error) {
                if ($("brainsModalStatus")) $("brainsModalStatus").textContent = "Error: " + r.error;
                return;
              }
              if ($("brainsModalStatus")) $("brainsModalStatus").textContent = "Unregistered '" + b.id + "' (files on disk kept intact).";
              if (FG.api.getActiveBrain() === b.id) {
                switchBrain("core").then(refreshBrainsList);
              } else {
                refreshBrainsList();
              }
            });
          };
          acts.appendChild(bDel);
        }
        card.appendChild(acts);

        if (state.editingBrainId === b.id) {
          var box = document.createElement("div");
          box.className = "brain-assign-box";
          var grid = document.createElement("div");
          grid.className = "brain-profile-grid";
          var pre = new Set(
            state.hermesProfiles
              .filter(function (p) { return p.assigned_brain_id === b.id; })
              .map(function (p) { return p.name; })
          );
          renderProfileCheckboxes(grid, pre);
          box.appendChild(grid);

          var foot = document.createElement("div");
          foot.className = "brain-form-foot";
          var syncLbl = document.createElement("label");
          syncLbl.className = "brain-chk";
          syncLbl.setAttribute("data-tip", "Automatic Conversation Sync|Automatically records conversation turns from connected Hermes agents into this brain.");
          var syncCb = document.createElement("input");
          syncCb.type = "checkbox";
          syncCb.checked = !!b.isolated;
          syncLbl.appendChild(syncCb);
          syncLbl.appendChild(document.createTextNode("Automatic Conversation Sync"));
          foot.appendChild(syncLbl);

          var bSave = document.createElement("button");
          bSave.className = "btn btn-sm btn-accent";
          bSave.textContent = "Save Connection";
          bSave.setAttribute("data-tip", "Save Agent Connections|Applies your selected Hermes profiles and sync preferences to this brain.");
          bSave.onclick = function () {
            var picked = Array.from(grid.querySelectorAll("input:checked")).map(function (el) { return el.value; });
            if (!picked.length) {
              if ($("brainsModalStatus")) $("brainsModalStatus").textContent = "Select at least one Hermes profile to wire.";
              return;
            }
            FG.api.assignBrain(base, b.id, { hermes_profiles: picked, sync_turns: !!syncCb.checked }).then(function (r) {
              if (r && r.error) {
                if ($("brainsModalStatus")) $("brainsModalStatus").textContent = "Error: " + r.error;
                return;
              }
              state.editingBrainId = null;
              if ($("brainsModalStatus")) $("brainsModalStatus").textContent = "Wired " + picked.join(", ") + " -> " + b.id + " (restart hermes-gateway to apply).";
              refreshBrainsList();
            });
          };
          foot.appendChild(bSave);
          box.appendChild(foot);
          card.appendChild(box);
        }

        listEl.appendChild(card);
      });

      if (newProfsEl) renderProfileCheckboxes(newProfsEl, null);

      var projEl = $("projectsList");
      if (projEl) {
        projEl.innerHTML = "";
        var curLayers = FG.api.getActiveLayers();
        var permOn = curLayers.indexOf("permanent") !== -1;

        var permCard = document.createElement("div");
        permCard.className = "brain-card" + (permOn ? " active" : "");
        var pHead = document.createElement("div");
        pHead.className = "brain-card-head";
        var pTitle = document.createElement("div");
        pTitle.className = "brain-card-title";
        pTitle.appendChild(document.createTextNode("Permanent Brain"));
        var pBadge = document.createElement("span");
        pBadge.className = "brain-badge";
        pBadge.textContent = permOn ? "ON (View & Sleep)" : "OFF";
        pTitle.appendChild(pBadge);
        pHead.appendChild(pTitle);
        pHead.appendChild(mkEl("span", "ops-card-meta",
          ((state.permanentCounts && state.permanentCounts.items) || 0) + " memories · " +
          ((state.permanentCounts && state.permanentCounts.links) || 0) + " links"));
        permCard.appendChild(pHead);
        var pActs = document.createElement("div");
        pActs.className = "brain-card-actions";
        var permLbl = document.createElement("label");
        permLbl.className = "brain-chk";
        var permCb = document.createElement("input");
        permCb.type = "checkbox";
        permCb.checked = permOn;
        permCb.onchange = function () {
          var next = FG.api.getActiveLayers();
          var idx = next.indexOf("permanent");
          if (permCb.checked && idx === -1) next.push("permanent");
          if (!permCb.checked && idx !== -1) next.splice(idx, 1);
          applyActiveLayers(next);
        };
        permLbl.appendChild(permCb);
        permLbl.appendChild(document.createTextNode("Show & Sleep Permanent"));
        pActs.appendChild(permLbl);
        var bPermSolo = mkEl("button", "btn btn-sm" + (permOn && curLayers.length === 1 ? " btn-accent" : ""), "View Only Permanent");
        bPermSolo.onclick = function () { applyActiveLayers(["permanent"]); };
        pActs.appendChild(bPermSolo);
        permCard.appendChild(pActs);
        projEl.appendChild(permCard);

        if (!state.projects || !state.projects.length) {
          projEl.appendChild(mkEl("div", "ops-card-meta", "No Project Brains registered under this brain yet. Attach any folder path below."));
        } else {
          state.projects.forEach(function (p) {
            var isLayerOn = p.exists_on_disk !== false && curLayers.indexOf(p.uid) !== -1;
            var isSolo = isLayerOn && curLayers.length === 1;
            var card = document.createElement("div");
            card.className = "brain-card" + (isLayerOn ? " active" : "");

            var head = document.createElement("div");
            head.className = "brain-card-head";
            var title = document.createElement("div");
            title.className = "brain-card-title";
            title.appendChild(document.createTextNode(p.name || p.uid));
            var badge = document.createElement("span");
            badge.className = "brain-badge";
            badge.textContent = p.exists_on_disk ? (isLayerOn ? "ON (View & Sleep)" : "OFF") : "Missing on Disk";
            title.appendChild(badge);
            head.appendChild(title);
            head.appendChild(mkEl("span", "ops-card-meta", (p.items || 0) + " memories · " + (p.links || 0) + " links"));
            card.appendChild(head);

            card.appendChild(mkEl("div", "brain-card-meta", "Path: " + p.root_path));
            if (p.summary) card.appendChild(mkEl("div", "brain-card-meta", p.summary));

            var acts = document.createElement("div");
            acts.className = "brain-card-actions";

            var pChkLbl = document.createElement("label");
            pChkLbl.className = "brain-chk";
            var pCb = document.createElement("input");
            pCb.type = "checkbox";
            pCb.checked = isLayerOn;
            pCb.disabled = !p.exists_on_disk;
            pCb.onchange = function () {
              var next = FG.api.getActiveLayers();
              var idx = next.indexOf(p.uid);
              if (pCb.checked && idx === -1) next.push(p.uid);
              if (!pCb.checked && idx !== -1) next.splice(idx, 1);
              applyActiveLayers(next);
            };
            pChkLbl.appendChild(pCb);
            pChkLbl.appendChild(document.createTextNode("Show & Sleep Project"));
            acts.appendChild(pChkLbl);

            var bViewP = document.createElement("button");
            bViewP.className = "btn btn-sm" + (isSolo ? " btn-accent" : "");
            bViewP.textContent = isSolo ? "Viewing Only This" : "Only This Project";
            bViewP.disabled = !p.exists_on_disk;
            bViewP.onclick = function () {
              applyActiveLayers([p.uid]);
            };
            acts.appendChild(bViewP);

            var bSleepP = document.createElement("button");
            bSleepP.className = "btn btn-sm";
            bSleepP.textContent = "Sleep Project";
            bSleepP.disabled = !p.exists_on_disk;
            bSleepP.onclick = function () {
              if (!base) return;
              bSleepP.disabled = true;
              bSleepP.textContent = "Sleeping…";
              if ($("brainsModalStatus")) $("brainsModalStatus").textContent = "Running Sleep & Dreaming on " + p.name + "…";
              FG.api.sleepProject(base, p.uid).then(function (r) {
                bSleepP.disabled = false;
                bSleepP.textContent = "Sleep Project";
                if (!r || r.error) {
                  if ($("brainsModalStatus")) $("brainsModalStatus").textContent = "Error: " + ((r && r.error) || "Sleep failed");
                  return;
                }
                var summary = p.name + ": " + formatSleepSummary(r.report || {});
                if ($("brainsModalStatus")) $("brainsModalStatus").textContent = summary;
                refreshProjectsList();
                if (FG.api.getActiveLayers().indexOf(p.uid) !== -1) {
                  replayAfterSleep(summary);
                }
              });
            };
            acts.appendChild(bSleepP);

            var bDelP = document.createElement("button");
            bDelP.className = "btn btn-sm";
            bDelP.textContent = "Unregister";
            bDelP.setAttribute("data-tip", "Unregister Project Brain|Removes this project from the list while keeping its .locira/ files intact on disk.");
            bDelP.onclick = function () {
              if (!base) return;
              FG.api.unregisterProject(base, p.uid).then(function (r) {
                if (r && r.error) {
                  if ($("brainsModalStatus")) $("brainsModalStatus").textContent = "Error: " + r.error;
                  return;
                }
                if ($("brainsModalStatus")) $("brainsModalStatus").textContent = "Unregistered project '" + p.name + "' (files on disk kept intact).";
                var next = FG.api.getActiveLayers().filter(function (id) { return id !== p.uid; });
                applyActiveLayers(next).then(refreshProjectsList);
              });
            };
            acts.appendChild(bDelP);

            card.appendChild(acts);
            projEl.appendChild(card);
          });
        }
      }
    }

    if ($("brainSelect")) {
      $("brainSelect").onchange = function (e) { switchBrain(e.target.value); };
    }
    if ($("btnBrainLayers")) {
      $("btnBrainLayers").onclick = function (e) {
        e.stopPropagation();
        var menu = $("brainLayersMenu");
        if (!menu) return;
        menu.classList.toggle("hidden");
        if (!menu.classList.contains("hidden")) {
          renderBrainLayersMenu();
        }
      };
    }
    document.addEventListener("click", function (e) {
      var menu = $("brainLayersMenu");
      var btn = $("btnBrainLayers");
      if (!menu || menu.classList.contains("hidden")) return;
      if (menu.contains(e.target) || (btn && btn.contains(e.target))) return;
      menu.classList.add("hidden");
    });
    if ($("btnBrainsModal")) {
      $("btnBrainsModal").onclick = function () {
        var modal = $("brainsModal");
        if (!modal) return;
        modal.classList.toggle("hidden");
        if (!modal.classList.contains("hidden")) {
          if ($("brainsModalStatus")) $("brainsModalStatus").textContent = "";
          Promise.all([refreshBrainsList(), refreshProjectsList()]).then(renderBrainsModal);
        }
      };
    }
    if ($("btnAddProject")) {
      $("btnAddProject").onclick = function () {
        var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
        var stEl = $("brainsModalStatus");
        if (!base) {
          if (stEl) stEl.textContent = "Demo mode — start live Locira server to register projects.";
          return;
        }
        var pPath = ($("newProjectPath") && $("newProjectPath").value.trim()) || "";
        var pName = ($("newProjectName") && $("newProjectName").value.trim()) || null;
        if (!pPath) {
          if (stEl) stEl.textContent = "Enter a project folder path first.";
          return;
        }
        FG.api.registerProject(base, { path: pPath, name: pName }).then(function (r) {
          if (!r || r.error) {
            if (stEl) stEl.textContent = "Error: " + ((r && r.error) || "failed to register project");
            return;
          }
          if ($("newProjectPath")) $("newProjectPath").value = "";
          if ($("newProjectName")) $("newProjectName").value = "";
          var proj = r.project || {};
          if (stEl) stEl.textContent = "Attached Project Brain '" + (proj.name || "") + "' (" + (proj.items || 0) + " memories).";
          refreshProjectsList().then(function () {
            if (proj.uid) {
              var next = FG.api.getActiveLayers();
              if (next.indexOf(proj.uid) === -1) next.push(proj.uid);
              applyActiveLayers(next);
            }
          });
        });
      };
    }
    if ($("btnExportPack")) {
      $("btnExportPack").onclick = function () {
        var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
        var stEl = $("brainsModalStatus");
        if (!base) {
          if (stEl) stEl.textContent = "Demo mode — start live Locira server to export .ctxpack.";
          return;
        }
        var packName = ($("packInstallName") && $("packInstallName").value.trim()) || "";
        var packTags = ($("packInstallTags") && $("packInstallTags").value.trim()) || "";
        if (stEl) stEl.textContent = "Exporting .ctxpack…";
        FG.api.exportPack(base, { name: packName, tags: packTags }).then(function (r) {
          if (!r || r.error || !r.blob) {
            if (stEl) stEl.textContent = "Error: " + ((r && r.error) || "export failed");
            return;
          }
          var url = URL.createObjectURL(r.blob);
          var a = document.createElement("a");
          a.href = url;
          a.download = r.filename || "locira-pack.ctxpack";
          document.body.appendChild(a);
          a.click();
          a.remove();
          setTimeout(function () { URL.revokeObjectURL(url); }, 1000);
          if (stEl) stEl.textContent = "Downloaded " + (r.filename || "locira-pack.ctxpack") + ".";
        });
      };
    }
    if ($("btnInstallPack")) {
      $("btnInstallPack").onclick = function () {
        var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
        var stEl = $("brainsModalStatus");
        if (!base) {
          if (stEl) stEl.textContent = "Demo mode — start live Locira server to install .ctxpack.";
          return;
        }
        var fileEl = $("packFileInput");
        var file = fileEl && fileEl.files && fileEl.files[0];
        var src = ($("packSourceInput") && $("packSourceInput").value.trim()) || "";
        if (!file && !src) {
          if (stEl) stEl.textContent = "Choose a .ctxpack file or enter a path / URL first.";
          return;
        }
        var mode = ($("packInstallMode") && $("packInstallMode").value) || "sub-brain";
        var name = ($("packInstallName") && $("packInstallName").value.trim()) || "";
        var tags = ($("packInstallTags") && $("packInstallTags").value.trim()) || "";
        var trustPack = $("packTrustGraduated") ? !!$("packTrustGraduated").checked : true;
        if (stEl) stEl.textContent = (mode === "merge" ? "Merging .ctxpack…" : "Installing sub-brain plugin…");
        var req = file
          ? FG.api.importPackUpload(base, file, { mode: mode, name: name, tags: tags, trustPack: trustPack })
          : FG.api.importPackSource(base, {
              source: src,
              mode: mode,
              name: name || null,
              tags: tags ? tags.split(",").map(function (s) { return s.trim(); }).filter(Boolean) : [],
              trust_pack: trustPack,
            });
        req.then(function (r) {
          if (!r || r.error || r.ok === false) {
            if (stEl) stEl.textContent = "Error: " + ((r && r.error) || "pack install failed");
            return;
          }
          if (fileEl) fileEl.value = "";
          if ($("packSourceInput")) $("packSourceInput").value = "";
          if (stEl) {
            stEl.textContent = (r.mode === "merge" ? "Merged pack '" : "Installed sub-brain '") +
              (r.name || r.pack_id || "pack") + "': +" + (r.imported || 0) + " new, " +
              (r.skipped || 0) + " skipped, " + (r.reindexed || 0) + " embedded.";
          }
          refreshProjectsList().then(function () {
            if (r.project_uid && r.mode === "sub-brain") {
              var next = FG.api.getActiveLayers();
              if (next.indexOf(r.project_uid) === -1) next.push(r.project_uid);
              applyActiveLayers(next);
            } else {
              loadBrain(state.filters.priv);
            }
          });
        });
      };
    }
    if ($("btnSleepAllProjects")) {
      $("btnSleepAllProjects").onclick = function () {
        runSleepAllAction($("btnSleepAllProjects"), "Sleep All Projects", $("brainsModalStatus"));
      };
    }
    if ($("btnCloseBrainsModal")) {
      $("btnCloseBrainsModal").onclick = function () { $("brainsModal").classList.add("hidden"); };
    }
    if ($("btnCreateBrain")) {
      $("btnCreateBrain").onclick = function () {
        var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
        var stEl = $("brainsModalStatus");
        if (!base) {
          if (stEl) stEl.textContent = "Demo mode — start live Locira server to create brains.";
          return;
        }
        var rawName = ($("newBrainName") && $("newBrainName").value.trim()) || "";
        if (!rawName) {
          if (stEl) stEl.textContent = "Enter a Brain Name / ID first.";
          return;
        }
        var picked = Array.from(($("newBrainProfiles") || document).querySelectorAll("#newBrainProfiles input:checked")).map(function (el) { return el.value; });
        var payload = {
          id: rawName,
          name: rawName,
          description: ($("newBrainDesc") && $("newBrainDesc").value.trim()) || "",
          path: ($("newBrainPath") && $("newBrainPath").value.trim()) || null,
          isolated: $("newBrainIsolated") ? !!$("newBrainIsolated").checked : true,
          sync_turns: $("newBrainSyncTurns") ? !!$("newBrainSyncTurns").checked : true,
          hermes_profiles: picked,
        };
        FG.api.createBrain(base, payload).then(function (r) {
          if (r && r.error) {
            if (stEl) stEl.textContent = "Error: " + r.error;
            return;
          }
          if ($("newBrainName")) $("newBrainName").value = "";
          if ($("newBrainDesc")) $("newBrainDesc").value = "";
          if ($("newBrainPath")) $("newBrainPath").value = "";
          var bid = r && r.brain && r.brain.id;
          if (stEl) {
            stEl.textContent = "Created brain '" + bid + "' at " + (r.brain && r.brain.path) +
              (picked.length ? (" (wired: " + picked.join(", ") + "; restart hermes-gateway to apply)") : "");
          }
          refreshBrainsList().then(function () {
            if (bid) switchBrain(bid);
          });
        });
      };
    }

    function closeLogModal() {
      if (state.logModalTimer) { clearTimeout(state.logModalTimer); state.logModalTimer = null; }
      if ($("logViewerModal")) $("logViewerModal").classList.add("hidden");
    }

    function openLogModal(opts) {
      opts = opts || {};
      var modal = $("logViewerModal");
      var bodyEl = $("logModalBody");
      if (!modal || !bodyEl) return;
      state.logModalOpts = opts;
      if ($("logModalTitle")) {
        $("logModalTitle").textContent = opts.title || (opts.type === "sleep" ? "Live Sleep Log" : (opts.type === "trainer" ? ("Brain Trainer Log · " + (opts.topic || "food")) : ("Attention Log · #" + opts.id)));
      }
      bodyEl.style.fontSize = state.logModalFontSize + "px";
      bodyEl.textContent = "Loading log…";
      modal.classList.remove("hidden");

      var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
      if (!base) {
        bodyEl.textContent = "Demo mode — live logs require a running Locira server.";
        return;
      }

      if (state.logModalTimer) { clearTimeout(state.logModalTimer); state.logModalTimer = null; }
      function tickModal() {
        if (!modal || modal.classList.contains("hidden")) return;
        var req = (opts.type === "sleep")
          ? FG.api.getSleepLog(base)
          : (opts.type === "trainer" ? FG.api.trainerLog(base, opts.topic || "food", 500) : FG.api.getPokeLog(base, opts.id));
        req.then(function (res) {
          if (!modal || modal.classList.contains("hidden")) return;
          if ($("logModalDot")) $("logModalDot").classList.toggle("hidden", !(res && res.running));
          var txt = (res && res.log) ? res.log : ((res && res.running) ? "Waiting for output…" : "No log output captured yet.");
          var autoChk = $("logModalAutoScroll");
          var nearBottom = (bodyEl.scrollHeight - bodyEl.scrollTop - bodyEl.clientHeight) < 40;
          var changed = bodyEl.textContent !== txt;
          if (changed) bodyEl.textContent = txt;
          if (autoChk && autoChk.checked && (changed || nearBottom)) {
            bodyEl.scrollTop = bodyEl.scrollHeight;
          }
          if (res && res.running) {
            state.logModalTimer = setTimeout(tickModal, 1200);
          } else {
            state.logModalTimer = setTimeout(tickModal, 4000);
          }
        });
      }
      tickModal();
    }

    function openLogPopout(opts) {
      opts = opts || {};
      var base = (state.data && state.data.baseUrl) || FG.api.resolveBase() || window.location.origin;
      var endpoint = opts.type === "sleep"
        ? "/v1/sleep/log"
        : (opts.type === "trainer"
          ? ("/v1/trainer/log?topic=" + encodeURIComponent(opts.topic || "food") + "&lines=600")
          : ("/v1/attention/pokes/" + encodeURIComponent(opts.id) + "/log"));
      var key = opts.type === "sleep" ? "sleep" : (opts.type === "trainer" ? ("trainer-" + (opts.topic || "food")) : ("poke-" + String(opts.id || "0")));
      var w = window.open("", "locira-log-" + key, "width=1120,height=780,resizable=yes,scrollbars=yes");
      if (!w) {
        openLogModal(opts);
        return;
      }
      var headers = { Accept: "application/json", "X-Locira-Brain": FG.api.getActiveBrain() || "core" };
      if (FG.api.hasSavedLayers()) {
        var curL = FG.api.getActiveLayers();
        headers["X-Locira-Layers"] = curL.length ? curL.join(",") : "__none__";
      }
      var titleTxt = opts.title || (opts.type === "sleep" ? "Live Sleep Consolidation Log" : (opts.type === "trainer" ? ("Brain Trainer Log · " + (opts.topic || "food")) : ("Attention Dispatch Log · #" + opts.id)));
      var html = "<!doctype html><html><head><meta charset=\"utf-8\"><title>Locira Log</title>" +
        "<style>" +
        "body{margin:0;background:#060a14;color:#e2e8f0;font-family:system-ui,sans-serif;display:flex;flex-direction:column;height:100vh;}" +
        ".bar{display:flex;align-items:center;justify-content:space-between;gap:10px;padding:10px 14px;background:#0f172a;border-bottom:1px solid #334155;font-size:13px;}" +
        ".tools{display:flex;align-items:center;gap:8px;flex-wrap:wrap;}" +
        "button{background:#1e293b;color:#e2e8f0;border:1px solid #475569;border-radius:6px;padding:4px 10px;cursor:pointer;font-size:12px;}" +
        "button:hover{background:#334155;}" +
        "pre{flex:1;margin:0;padding:14px 16px;overflow:auto;font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;font-size:13px;line-height:1.5;white-space:pre-wrap;word-break:break-word;}" +
        "</style></head><body>" +
        "<div class=\"bar\"><div><strong id=\"ttl\"></strong> <span id=\"st\" style=\"color:#94a3b8;margin-left:8px;\">Connecting…</span></div>" +
        "<div class=\"tools\"><label style=\"display:inline-flex;align-items:center;gap:5px;font-size:12px;\"><input id=\"auto\" type=\"checkbox\" checked> Auto-scroll</label>" +
        "<button id=\"fdn\">A-</button><button id=\"fup\">A+</button><button id=\"cpy\">Copy</button></div></div>" +
        "<pre id=\"out\">Loading…</pre>" +
        "<scr" + "ipt>" +
        "var BASE=" + JSON.stringify(base) + ",EP=" + JSON.stringify(endpoint) + ",HDR=" + JSON.stringify(headers) + ",TTL=" + JSON.stringify(titleTxt) + ";" +
        "document.title=TTL;document.getElementById('ttl').textContent=TTL;" +
        "var out=document.getElementById('out'),st=document.getElementById('st'),auto=document.getElementById('auto'),fs=13;" +
        "document.getElementById('fdn').onclick=function(){fs=Math.max(10,fs-1);out.style.fontSize=fs+'px';};" +
        "document.getElementById('fup').onclick=function(){fs=Math.min(24,fs+1);out.style.fontSize=fs+'px';};" +
        "document.getElementById('cpy').onclick=function(){if(navigator.clipboard&&navigator.clipboard.writeText)navigator.clipboard.writeText(out.textContent||'');};" +
        "function tick(){fetch(BASE+EP,{headers:HDR,cache:'no-store'}).then(function(r){return r.ok?r.json():null;}).then(function(d){" +
        "if(d){var near=(out.scrollHeight-out.scrollTop-out.clientHeight)<40;var txt=d.log||(d.running?'Waiting for output…':'No log output captured yet.');" +
        "var ch=out.textContent!==txt;if(ch)out.textContent=txt;st.textContent=d.running?'LIVE · RUNNING':'FINISHED';" +
        "if(auto.checked&&(ch||near))out.scrollTop=out.scrollHeight;}setTimeout(tick,d&&d.running?1200:3500);" +
        "}).catch(function(){st.textContent='Disconnected';setTimeout(tick,3000);});}tick();" +
        "</scr" + "ipt></body></html>";
      w.document.open();
      w.document.write(html);
      w.document.close();
    }

    if ($("logModalClose")) $("logModalClose").onclick = closeLogModal;
    if ($("logModalFontDown")) {
      $("logModalFontDown").onclick = function () {
        state.logModalFontSize = Math.max(10, state.logModalFontSize - 1);
        if ($("logModalBody")) $("logModalBody").style.fontSize = state.logModalFontSize + "px";
      };
    }
    if ($("logModalFontUp")) {
      $("logModalFontUp").onclick = function () {
        state.logModalFontSize = Math.min(24, state.logModalFontSize + 1);
        if ($("logModalBody")) $("logModalBody").style.fontSize = state.logModalFontSize + "px";
      };
    }
    if ($("logModalCopy")) {
      $("logModalCopy").onclick = function () {
        var b = $("logModalBody");
        if (b && navigator.clipboard && navigator.clipboard.writeText) {
          navigator.clipboard.writeText(b.textContent || "");
        }
      };
    }
    if ($("logModalPopout")) {
      $("logModalPopout").onclick = function () {
        if (state.logModalOpts) openLogPopout(state.logModalOpts);
      };
    }

    function pollExpandedPokeLogs() {
      if (state.pokeLogTimer) { clearTimeout(state.pokeLogTimer); state.pokeLogTimer = null; }
      if (!$("opsDrawer") || $("opsDrawer").classList.contains("hidden") || state.opsTab !== "pokes") return;
      var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
      if (!base) return;
      var openIds = Object.keys(state.expandedPokeLogs).filter(function (k) {
        return !!state.expandedPokeLogs[k] && !!document.querySelector('[data-poke-log-id="' + k + '"]');
      });
      if (!openIds.length) return;
      Promise.all(openIds.map(function (pid) {
        return FG.api.getPokeLog(base, pid).then(function (res) { return { pid: pid, res: res }; });
      })).then(function (results) {
        var anyRunning = false;
        results.forEach(function (entry) {
          var box = document.querySelector('[data-poke-log-id="' + entry.pid + '"]');
          if (!box || !entry.res) return;
          var nearBottom = (box.scrollHeight - box.scrollTop - box.clientHeight) < 32;
          box.textContent = entry.res.log || (entry.res.running ? "Starting agent process…" : "No log output captured yet.");
          if (nearBottom) box.scrollTop = box.scrollHeight;
          if (entry.res.running) anyRunning = true;
        });
        if (anyRunning && !$("opsDrawer").classList.contains("hidden") && state.opsTab === "pokes") {
          state.pokeLogTimer = setTimeout(pollExpandedPokeLogs, 1200);
        }
      });
    }

    function setOpsTabActive(tab) {
      if (state.opsPollTimer) { clearTimeout(state.opsPollTimer); state.opsPollTimer = null; }
      if (state.pokeLogTimer) { clearTimeout(state.pokeLogTimer); state.pokeLogTimer = null; }
      if (state.trainerLogTimer) { clearTimeout(state.trainerLogTimer); state.trainerLogTimer = null; }
      state.opsTab = tab;
      [
        ["tabOpsPokes", "pokes"],
        ["tabOpsDiscoveries", "discoveries"],
        ["tabOpsSelf", "self"],
        ["tabOpsSim", "sim"],
        ["tabOpsRsi", "rsi"],
        ["tabOpsTrainer", "trainer"],
      ].forEach(function (pair) {
        var el = $(pair[0]);
        if (el) el.classList.toggle("btn-accent", pair[1] === tab);
      });
      renderOpsDrawer();
    }

    function mkEl(tag, cls, text) {
      var el = document.createElement(tag);
      if (cls) el.className = cls;
      if (text != null) el.textContent = FG.redactText ? FG.redactText(text) : String(text);
      return el;
    }

    function renderOpsDrawer() {
      var body = $("opsBody");
      var st = $("opsStatus");
      if (!body) return;
      state.refreshOpsDrawer = renderOpsDrawer;
      var base = state.data && state.data.baseUrl;
      body.innerHTML = "";
      if (!base) {
        if (st) st.textContent = "Demo mode — start the live Locira server for live Attention, Failure Memory, and Optimizer data.";
        return;
      }
      if (st) st.textContent = "Loading " + state.opsTab + "…";

      if (state.opsTab === "pokes") {
        var ATTENTION_KIND_LABELS = {
          deadline: "Deadline",
          reminder: "Reminder",
          birthday: "Birthday",
          project_stall: "Stalled Project",
          unresolved_sim: "Unresolved Failure Record",
          probationary_lesson: "Almost Graduated Lesson",
          stale_anchor: "Changed Source File Anchor",
          curiosity_gap: "Curiosity Gap",
          discovery_share: "Discovery Share",
        };
        if (state.opsPollTimer) {
          clearTimeout(state.opsPollTimer);
          state.opsPollTimer = null;
        }
        Promise.all([FG.api.listPokes(base), FG.api.attentionStatus(base)]).then(function (parts) {
          var res = parts[0] || {};
          var attSt = parts[1] || {};
          var allPokes = res.pokes || [];
          var pokes = allPokes.filter(function (p) { return p.kind !== "discovery_share" && p.status !== "done"; });
          var discoveryPokes = allPokes.filter(function (p) { return p.kind === "discovery_share" && p.status !== "done"; });
          var activeCount = (attSt.active_pokes && attSt.active_pokes.length) || 0;
          var activeIdSet = {};
          (attSt.active_pokes || []).forEach(function (ap) { activeIdSet[ap.id] = true; });
          var maxConc = attSt.active_concurrency || attSt.idle_max_concurrent || attSt.max_concurrent || 4;
          if (st) {
            if (attSt.running_now) {
              if (activeCount > 1) {
                st.textContent = "Processing " + activeCount +
                  " messages in parallel (up to " + maxConc + ")" +
                  (attSt.hermes_desktop ? " (Watch in Hermes Desktop)" : "");
              } else {
                st.textContent = "Processing" + (attSt.current_poke_id ? (" #" + attSt.current_poke_id) : "") +
                  (attSt.current_poke_title ? (": " + attSt.current_poke_title.slice(0, 32)) : "…") +
                  (attSt.hermes_desktop ? " (Watch in Hermes Desktop)" : "");
              }
            } else {
              st.textContent = pokes.length + " active Attention message(s)" +
                (attSt.processed_total ? (" · " + attSt.processed_total + " processed") : "");
            }
          }
          body.innerHTML = "";

          var procCard = mkEl("div", "ops-card");
          var procHead = document.createElement("div");
          procHead.style.cssText = "display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;";
          procHead.appendChild(mkEl("div", "ops-card-title", "Automatic Queue Processor (" + (attSt.executor || "none") +
            (attSt.hermes_desktop ? " · Hermes Desktop" : "") + ")"));
          var bProcNow = mkEl("button", "btn btn-sm btn-accent",
            attSt.queue_draining ? ("⏳ Processing (" + activeCount + "/" + maxConc + ")…") :
            (activeCount > 0 ? ("▶ Process Queue (" + activeCount + "/" + maxConc + " active)") : "▶ Process Queue Now"));
          bProcNow.id = "btnOpsProcessQueue";
          bProcNow.disabled = !!attSt.queue_draining;
          bProcNow.setAttribute("data-tip", "Process All Queued Messages Now|Immediately dispatches all open Attention messages currently in the queue (up to " + maxConc + " in parallel), bypassing Quiet Hours, cooldowns, and retry caps.");
          bProcNow.onclick = function () {
            bProcNow.disabled = true;
            bProcNow.textContent = "⏳ Starting…";
            FG.api.processAttentionQueue(base, { ignore_quiet_hours: true }).then(function (r) {
              if (!r || r.ok === false) {
                bProcNow.disabled = false;
                bProcNow.textContent = "▶ Process Queue Now";
                if (st) st.textContent = (r && r.error) || "Failed to start queue processor";
                return;
              }
              if (st) st.textContent = r.message || "Started";
              setTimeout(renderOpsDrawer, 350);
            });
          };
          procHead.appendChild(bProcNow);
          procCard.appendChild(procHead);

          if (attSt.block_reason) {
            var warn = mkEl("div", "ops-card-meta", "⚠ " + attSt.block_reason);
            warn.style.color = "#fbbf24";
            warn.style.marginTop = "4px";
            procCard.appendChild(warn);
          } else {
            var parTxt = attSt.idle_detected
              ? ("Idle: up to " + (attSt.idle_max_concurrent || 4) + " parallel")
              : ("Busy: up to " + (attSt.max_concurrent || 4) + " parallel");
            var okLine = mkEl("div", "ops-card-meta",
              "Automatic Processing Ready · Every " + (attSt.tick_secs || 300) + " seconds · Up to " +
              (attSt.max_per_tick || 4) + " per cycle · " + parTxt +
              (attSt.last_summary ? (" · " + attSt.last_summary) : ""));
            okLine.style.color = "#34d399";
            okLine.style.marginTop = "4px";
            procCard.appendChild(okLine);
          }

          var toggleRow = document.createElement("div");
          toggleRow.style.cssText = "display:flex;gap:12px;flex-wrap:wrap;margin-top:6px;font-size:11.5px;";

          var lblAuto = document.createElement("label");
          lblAuto.style.cssText = "display:inline-flex;align-items:center;gap:5px;cursor:pointer;";
          lblAuto.setAttribute("data-tip", "Toggle Automatic Processing|Enables or pauses background Attention queue dispatches across cycles.|on:Automatically picks up and runs due Attention messages on schedule.|off:Stops automatic background runs (manual Run buttons still work).");
          var cbAuto = document.createElement("input");
          cbAuto.type = "checkbox";
          cbAuto.checked = attSt.enabled !== false;
          cbAuto.onchange = function () {
            FG.api.saveSettings(base, { "attention.enabled": !!cbAuto.checked }).then(function () {
              syncSettingsUI(base);
              renderOpsDrawer();
            });
          };
          lblAuto.appendChild(cbAuto);
          lblAuto.appendChild(document.createTextNode("Automatic Processing"));
          toggleRow.appendChild(lblAuto);

          var lblQuiet = document.createElement("label");
          lblQuiet.style.cssText = "display:inline-flex;align-items:center;gap:5px;cursor:pointer;";
          lblQuiet.setAttribute("data-tip", "Ignore Quiet Hours|Controls whether automatic queue processing runs overnight during Quiet Hours.|on:Runs Attention dispatches 24/7 around the clock.|off:Pauses background runs between your Quiet Hours Start and End hours.");
          var cbQuiet = document.createElement("input");
          cbQuiet.type = "checkbox";
          cbQuiet.checked = !!attSt.ignore_quiet_hours;
          cbQuiet.onchange = function () {
            FG.api.saveSettings(base, { "attention.ignore_quiet_hours": !!cbQuiet.checked }).then(function () {
              syncSettingsUI(base);
              renderOpsDrawer();
            });
          };
          lblQuiet.appendChild(cbQuiet);
          lblQuiet.appendChild(document.createTextNode("Ignore Quiet Hours"));
          toggleRow.appendChild(lblQuiet);

          var lblYolo = document.createElement("label");
          lblYolo.style.cssText = "display:inline-flex;align-items:center;gap:5px;cursor:pointer;";
          lblYolo.setAttribute("data-tip", "Hermes YOLO Mode (--yolo)|Passes --yolo to Hermes CLI dispatches to bypass unattended confirmation prompts for shell commands (such as rm -rf).|on:Hermes runs with --yolo and can run shell/cleanup commands without blocking (recommended inside Docker sandboxes).|off:Hermes blocks destructive commands in unattended mode (safer on your personal host).");
          var cbYolo = document.createElement("input");
          cbYolo.type = "checkbox";
          cbYolo.checked = !!attSt.hermes_yolo;
          cbYolo.onchange = function () {
            FG.api.saveSettings(base, { "attention.hermes_yolo": !!cbYolo.checked }).then(function () {
              syncSettingsUI(base);
              renderOpsDrawer();
            });
          };
          lblYolo.appendChild(cbYolo);
          lblYolo.appendChild(document.createTextNode("YOLO Mode (--yolo)"));
          toggleRow.appendChild(lblYolo);

          procCard.appendChild(toggleRow);

          var topBar = mkEl("div", "ops-card-actions");
          var bOpenDesk = mkEl("button", "btn btn-sm", "🖥 Open Hermes Desktop");
          bOpenDesk.setAttribute("data-tip", "Open Hermes Desktop Window|Launches Hermes Desktop so live dispatched sessions stream visibly in its sidebar.");
          bOpenDesk.onclick = function () {
            FG.api.openHermesDesktop(base).then(function (r) {
              if (st && r) st.textContent = r.message || r.error || "Hermes Desktop check finished.";
            });
          };
          var bClearAll = mkEl("button", "btn btn-sm", "Clear All Messages");
          bClearAll.id = "btnClearAllPokes";
          bClearAll.setAttribute("data-tip", "Clear All Open Attention Messages|Marks every open Attention message below as Done so it is removed from the active inbox.");
          bClearAll.disabled = !allPokes.length;
          bClearAll.onclick = function () {
            bClearAll.disabled = true;
            FG.api.clearPokes(base).then(function (r) {
              if (st && r) st.textContent = "Cleared " + (r.cleared || 0) + " Attention message(s)";
              renderOpsDrawer();
            });
          };
          var bRefreshPokes = mkEl("button", "btn btn-sm", "↻ Scan Brain Now");
          bRefreshPokes.setAttribute("data-tip", "Rescan Attention Sources|Scans deadlines, reminders, stalled projects, changed file anchors, and failure records right now.");
          bRefreshPokes.onclick = function () { renderOpsDrawer(); };
          topBar.appendChild(bOpenDesk);
          topBar.appendChild(bClearAll);
          topBar.appendChild(bRefreshPokes);
          procCard.appendChild(topBar);
          body.appendChild(procCard);

          if (discoveryPokes.length > 0) {
            var dsCard = mkEl("div", "ops-card");
            dsCard.style.cssText = "display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;padding:8px 10px;";
            dsCard.appendChild(mkEl("div", "ops-card-meta",
              "✦ " + discoveryPokes.length + " solved discovery notification(s) are in the Discoveries tab."));
            var dsActs = document.createElement("div");
            dsActs.style.cssText = "display:flex;gap:6px;flex-wrap:wrap;";
            var bOpenDisc = mkEl("button", "btn btn-sm", "Open Discoveries");
            bOpenDisc.onclick = function () { setOpsTabActive("discoveries"); };
            var bDismissDisc = mkEl("button", "btn btn-sm", "Dismiss Notifications");
            bDismissDisc.onclick = function () {
              bDismissDisc.disabled = true;
              Promise.all(discoveryPokes.map(function (dp) {
                return FG.api.resolvePoke(base, dp.id, "done");
              })).then(renderOpsDrawer);
            };
            dsActs.appendChild(bOpenDisc);
            dsActs.appendChild(bDismissDisc);
            dsCard.appendChild(dsActs);
            body.appendChild(dsCard);
          }

          if (!pokes.length) { body.appendChild(mkEl("div", "ops-card-meta", "No active Attention messages.")); return; }
          var hasExpandedLog = false;
          pokes.slice(0, 25).forEach(function (p) {
            var isRunning = !!activeIdSet[p.id] || p.status === "in_flight";
            var canViewLog = isRunning || (p.attempt_count && p.attempt_count > 0) || !!p.last_dispatch_result;
            var isLogOpen = !!state.expandedPokeLogs[p.id];
            if (isLogOpen) hasExpandedLog = true;

            var card = mkEl("div", "ops-card" + (isRunning ? " in-flight" : ""));
            var kindLbl = ATTENTION_KIND_LABELS[p.kind] || p.kind;
            var regLbl = (FG.REGIONS && FG.REGIONS[p.brain_region] && FG.REGIONS[p.brain_region].label) || p.brain_region;
            var titleEl = mkEl("div", "ops-card-title",
              "#" + p.id + " [" + kindLbl + "] " + (isRunning ? "⏳ Running in Agent (click to watch live) · " : "") + p.title);
            if (canViewLog) {
              titleEl.style.cursor = "pointer";
              titleEl.onclick = function () {
                state.expandedPokeLogs[p.id] = !state.expandedPokeLogs[p.id];
                renderOpsDrawer();
              };
            }
            card.appendChild(titleEl);
            card.appendChild(mkEl("div", "ops-card-meta",
              "Status: " + (isRunning ? "Running (waiting on agent)" : p.status) +
              " · Priority Score: " + Number(p.score || 0).toFixed(2) +
              " · Region: " + regLbl +
              (p.attempt_count ? (" · Attempts: " + p.attempt_count) : "")));
            card.appendChild(mkEl("div", "", p.body));
            if (p.last_dispatch_result) {
              card.appendChild(mkEl("div", "ops-card-meta", "Last Run: " + String(p.last_dispatch_result).slice(0, 140)));
            }
            var acts = mkEl("div", "ops-card-actions");
            var bRunOne = mkEl("button", "btn btn-sm btn-accent", isRunning ? "⏳ Running…" : "▶ Run Agent Now");
            bRunOne.disabled = isRunning || activeCount >= maxConc;
            bRunOne.setAttribute("data-tip", "Run Active Agent on This Message|Immediately dispatches this Attention message to your active agent and streams live output.");
            bRunOne.onclick = function () {
              bRunOne.disabled = true;
              bRunOne.textContent = "⏳ Starting…";
              state.expandedPokeLogs[p.id] = true;
              FG.api.processAttentionQueue(base, { poke_id: p.id, ignore_quiet_hours: true }).then(function (r) {
                if (!r || r.ok === false) {
                  bRunOne.disabled = false;
                  bRunOne.textContent = "▶ Run Agent Now";
                  if (st) st.textContent = (r && r.error) || ("Failed to start #" + p.id);
                  setTimeout(renderOpsDrawer, 1500);
                  return;
                }
                if (st) st.textContent = r.message || ("Started #" + p.id);
                setTimeout(renderOpsDrawer, 250);
              });
            };
            acts.appendChild(bRunOne);
            if (canViewLog) {
              var bLog = mkEl("button", "btn btn-sm", isLogOpen ? "▾ Hide Log" : (isRunning ? "▸ Watch Live Log" : "▸ View Log"));
              bLog.setAttribute("data-tip", "Toggle Live Terminal Output|Streams stdout/stderr live while the agent works on this Attention card.");
              bLog.onclick = function () {
                state.expandedPokeLogs[p.id] = !state.expandedPokeLogs[p.id];
                renderOpsDrawer();
              };
              acts.appendChild(bLog);
            }
            var bDone = mkEl("button", "btn btn-sm", "Mark Done");
            bDone.setAttribute("data-tip", "Mark Done|Dismisses this Attention message permanently unless reopened manually.");
            bDone.onclick = function () { FG.api.resolvePoke(base, p.id, "done").then(renderOpsDrawer); };
            var bSnooze = mkEl("button", "btn btn-sm", "Snooze 24 Hours");
            bSnooze.setAttribute("data-tip", "Snooze 24 Hours|Hides this Attention message for one full day.");
            bSnooze.onclick = function () { FG.api.resolvePoke(base, p.id, "snoozed", 24).then(renderOpsDrawer); };
            var bDry = mkEl("button", "btn btn-sm", "Preview Command");
            bDry.setAttribute("data-tip", "Preview Dispatch Command|Shows the exact agent command and prompt that would run without launching anything.");
            bDry.onclick = function () {
              FG.api.dispatchPoke(base, p.id, true).then(function (d) {
                if (st && d) st.textContent = "Preview [" + (d.executor || "none") + "]: " + (d.command_preview || "ready");
              });
            };
            acts.appendChild(bDone); acts.appendChild(bSnooze); acts.appendChild(bDry);
            card.appendChild(acts);

            if (isLogOpen) {
              var termWrap = mkEl("div", "poke-term-wrap");
              var termHead = mkEl("div", "poke-term-head");
              var lblSpan = document.createElement("span");
              if (isRunning) {
                var dot = mkEl("span", "poke-live-dot");
                lblSpan.appendChild(dot);
                lblSpan.appendChild(document.createTextNode("Live Agent Terminal · #" + p.id));
              } else {
                lblSpan.textContent = "Last Dispatch Output · #" + p.id;
              }
              termHead.appendChild(lblSpan);
              var pre = document.createElement("pre");
              pre.className = "poke-term";
              pre.setAttribute("data-poke-log-id", String(p.id));
              pre.textContent = "Loading log…";
              var termBtns = mkEl("span", "poke-term-btns");
              var bExpandLog = mkEl("button", "btn btn-sm", "⤢ Expand");
              bExpandLog.onclick = function () {
                openLogModal({ type: "poke", id: p.id, title: "#" + p.id + " · " + p.title });
              };
              var bPopLog = mkEl("button", "btn btn-sm", "↗ Pop Out");
              bPopLog.onclick = function () {
                openLogPopout({ type: "poke", id: p.id, title: "#" + p.id + " · " + p.title });
              };
              var bCopyLog = mkEl("button", "btn btn-sm", "Copy");
              bCopyLog.onclick = function () {
                if (navigator.clipboard && navigator.clipboard.writeText) {
                  navigator.clipboard.writeText(pre.textContent || "");
                }
              };
              termBtns.appendChild(bExpandLog);
              termBtns.appendChild(bPopLog);
              termBtns.appendChild(bCopyLog);
              termHead.appendChild(termBtns);
              termWrap.appendChild(termHead);
              termWrap.appendChild(pre);
              card.appendChild(termWrap);
            }
            body.appendChild(card);
          });

          if (hasExpandedLog) {
            pollExpandedPokeLogs();
          }

          if ((attSt.running_now || attSt.queue_draining) && $("opsDrawer") && !$("opsDrawer").classList.contains("hidden") && state.opsTab === "pokes") {
            state.opsPollTimer = setTimeout(renderOpsDrawer, 4000);
          }
        });
      } else if (state.opsTab === "discoveries") {
        Promise.all([FG.api.curiosityStatus(base), FG.api.listDiscoveries(base)]).then(function (parts) {
          var cst = parts[0] || {};
          var discs = (parts[1] && parts[1].discoveries) || [];
          var pendingCnt = cst.pending_discoveries != null ? cst.pending_discoveries : discs.length;
          var verifiedCnt = cst.verified_discoveries || 0;
          var debunkedCnt = cst.debunked_discoveries || 0;
          if (st) {
            st.textContent = (cst.enabled ? "Curiosity Active" : "Curiosity Paused") +
              " · Mode: " + (cst.band || "selective") +
              " · " + (cst.pokes_last_24h || 0) + "/" + (cst.max_pokes_per_day || 2) + " runs per 24 hours · " +
              pendingCnt + " pending · " + verifiedCnt + " verified · " + debunkedCnt + " debunked";
          }
          body.innerHTML = "";
          var seedBar = mkEl("div", "ops-card");
          var seedHead = document.createElement("div");
          seedHead.style.cssText = "display:flex;align-items:center;justify-content:space-between;gap:8px;";
          seedHead.appendChild(mkEl("div", "ops-card-title", "Seed Curiosity Question"));
          var bInvoke = mkEl("button", "btn btn-sm btn-accent", "✦ Invoke Curiosity Now");
          bInvoke.id = "btnOpsInvokeCuriosity";
          bInvoke.setAttribute("data-tip", "Invoke Curiosity Cycle Now|Immediately scans gaps or explores your typed question and animates a live 3D Curiosity Wave.");
          bInvoke.onclick = function () {
            var q = inp.value.trim();
            if (q) {
              inp.value = "";
              invokeCuriosityCycle({ question: q });
            } else {
              invokeCuriosityCycle();
            }
          };
          seedHead.appendChild(bInvoke);
          seedBar.appendChild(seedHead);
          var row = document.createElement("div");
          row.style.cssText = "display:flex;gap:6px;margin-top:6px;";
          var inp = document.createElement("input");
          inp.type = "text";
          inp.placeholder = "For example: Why do miso and brown butter pair so well?";
          inp.setAttribute("data-tip", "Curiosity Question Input|Enter a question to queue or click Invoke Curiosity Now to explore it immediately.");
          inp.style.cssText = "flex:1;padding:5px 8px;border-radius:6px;border:1px solid rgba(148,163,184,0.28);background:rgba(15,23,42,0.7);color:#e2e8f0;font-size:12px;";
          var bSeed = mkEl("button", "btn btn-sm btn-accent", "Save Question");
          bSeed.setAttribute("data-tip", "Save Curiosity Question|Queues this question in your Curiosity backlog for exploration.");
          bSeed.onclick = function () {
            var q = inp.value.trim();
            if (!q) return;
            FG.api.seedCuriosity(base, q).then(function () {
              inp.value = "";
              renderOpsDrawer();
            });
          };
          row.appendChild(inp); row.appendChild(bSeed);
          seedBar.appendChild(row);
          body.appendChild(seedBar);

          if (!discs.length) {
            body.appendChild(mkEl("div", "ops-card-meta",
              "No pending discoveries to review (" + verifiedCnt + " verified, " + debunkedCnt +
              " debunked automatically). Locira auto-validates discoveries from empirical tests, recall usage, and sleep."));
            return;
          }
          discs.forEach(function (d) {
            var card = mkEl("div", "ops-card");
            card.appendChild(mkEl("div", "ops-card-title", "#" + d.id + " · " + d.title));
            card.appendChild(mkEl("div", "ops-card-meta",
              "Discovery Score: " + Number(d.discovery_score || 0).toFixed(2) +
              " · Trust: " + Number(d.trust_score || 0).toFixed(2) +
              (d.shared ? " · Shared" : " · Quiet") +
              (d.topic_path ? (" · " + d.topic_path) : "")));
            card.appendChild(mkEl("div", "", d.content));
            var acts = mkEl("div", "ops-card-actions");
            var bLove = mkEl("button", "btn btn-sm btn-accent", "✓ Verify");
            bLove.setAttribute("data-tip", "Verify Discovery (Optional Override)|Boosts trust, records a positive preference in the Self-Model, locks this discovery into the constellation, and removes it from the pending list. Locira also auto-verifies tested or repeatedly helpful discoveries.");
            bLove.onclick = function () {
              FG.api.discoveryFeedback(base, d.id, "verified").then(function () {
                loadBrain(state.filters.priv).then(function () {
                  if (state.brain && state.brain.lockInNode) state.brain.lockInNode(d.id, true);
                  setFiringStatus("Discovery verified & locked ✓", "curiosity");
                });
                renderOpsDrawer();
              });
            };
            var bFlop = mkEl("button", "btn btn-sm", "✕ Debunk");
            bFlop.setAttribute("data-tip", "Debunk Discovery (Optional Override)|Lowers trust, teaches Locira what to avoid, quarantines unhelpful findings to the Amygdala, and removes them from the pending list.");
            bFlop.onclick = function () {
              FG.api.discoveryFeedback(base, d.id, "debunked").then(function () {
                loadBrain(state.filters.priv).then(function () {
                  if (state.brain && state.brain.lockInNode) state.brain.lockInNode(d.id, false);
                  setFiringStatus("Discovery debunked & quarantined", "frozen");
                });
                renderOpsDrawer();
              });
            };
            acts.appendChild(bLove); acts.appendChild(bFlop);
            card.appendChild(acts);
            body.appendChild(card);
          });
        });
      } else if (state.opsTab === "self") {
        FG.api.getSelfProfile(base).then(function (prof) {
          if (!prof) { if (st) st.textContent = "Unable to load Self-Model profile."; return; }
          if (st) {
            st.textContent = "Temperament: " + (prof.base_temperament || "curious") +
              " · " + (prof.likes || []).length + " likes · " +
              (prof.dislikes || []).length + " dislikes · " +
              (prof.mind_changes || []).length + " mind-changes";
          }
          body.innerHTML = "";
          function renderGroup(title, list, badge) {
            if (!list || !list.length) return;
            var hdr = mkEl("div", "ops-card-meta", title);
            hdr.style.margin = "8px 0 4px";
            body.appendChild(hdr);
            list.forEach(function (tr) {
              var card = mkEl("div", "ops-card");
              card.appendChild(mkEl("div", "ops-card-title", "[" + (badge || tr.predicate) + "] " + tr.object_val));
              card.appendChild(mkEl("div", "ops-card-meta",
                "Valence: " + Number(tr.valence || 0).toFixed(2) +
                " · Confidence: " + Number(tr.confidence || 0).toFixed(2) +
                " · Evidence Count: " + (tr.evidence_count || 1)));
              if (tr.rationale) card.appendChild(mkEl("div", "", tr.rationale));
              var acts = mkEl("div", "ops-card-actions");
              var bPrune = mkEl("button", "btn btn-sm", "✕ Remove Trait");
              bPrune.setAttribute("data-tip", "Remove Self-Model Trait|Deletes this preference or curiosity trait from Locira's Self-Model.");
              bPrune.onclick = function () {
                FG.api.pruneSelfTrait(base, tr.id).then(renderOpsDrawer);
              };
              acts.appendChild(bPrune);
              card.appendChild(acts);
              body.appendChild(card);
            });
          }
          renderGroup("STARTING TEMPERAMENT", prof.temperament, "temperament");
          renderGroup("EARNED LIKES", prof.likes, "likes");
          renderGroup("EARNED DISLIKES (AMYGDALA)", prof.dislikes, "dislikes");
          renderGroup("CURRENTLY CURIOUS ABOUT", prof.curious_about, "curious");
          renderGroup("CHANGED MIND (SUPERSEDED)", prof.mind_changes, "evolved");
          if (!(prof.temperament || []).length && !(prof.likes || []).length && !(prof.dislikes || []).length && !(prof.curious_about || []).length) {
            body.appendChild(mkEl("div", "ops-card-meta", "Self-Model is currently blank. Enable Emergent Self-Model in Settings or rate Curiosity Discoveries."));
          }
        });
      } else if (state.opsTab === "sim") {
        FG.api.listSim(base).then(function (res) {
          var probs = (res && res.problems) || [];
          if (st) st.textContent = probs.length + " Failure Memory record(s)";
          body.innerHTML = "";
          if (!probs.length) { body.appendChild(mkEl("div", "ops-card-meta", "No Failure Memory records logged yet.")); return; }
          probs.forEach(function (rec) {
            var p = rec.problem || {};
            var atts = rec.attempts || [];
            var card = mkEl("div", "ops-card");
            card.appendChild(mkEl("div", "ops-card-title", p.code + " [" + p.status + " | " + (p.failure_class || "unknown") + "]"));
            card.appendChild(mkEl("div", "", p.root_cause));
            card.appendChild(mkEl("div", "ops-card-meta", atts.length + " verification attempt(s)" + (rec.aliases && rec.aliases.length ? " · aliases: " + rec.aliases.join(", ") : "")));
            atts.slice(-2).forEach(function (a) {
              card.appendChild(mkEl("div", "ops-card-meta", "• " + (a.model_id || "model") + ": " + a.what + " (" + a.passed + "/" + a.total + " passed, missed=" + (a.missed || []).length + ")"));
            });
            body.appendChild(card);
          });
        });
      } else if (state.opsTab === "rsi") {
        FG.api.rsiStatus(base).then(function (res) {
          var runs = (res && res.runs) || [];
          var profs = (res && res.profiles) || [];
          if (st) st.textContent = profs.length + " tuning profile(s), " + runs.length + " optimization run(s)";
          body.innerHTML = "";
          var ctrl = mkEl("div", "ops-card-actions");
          var bShadow = mkEl("button", "btn btn-sm", "Run Dry-Run Tune");
          bShadow.setAttribute("data-tip", "Run Dry-Run Optimizer|Tests candidate brain region weight improvements without modifying your live settings.");
          bShadow.onclick = function () { FG.api.rsiTuneCpu(base, false).then(renderOpsDrawer); };
          var bApply = mkEl("button", "btn btn-sm btn-accent", "Tune and Apply");
          bApply.setAttribute("data-tip", "Run Tune and Apply|Evaluates improved weights and applies them automatically only if all 5 safety gates pass.");
          bApply.onclick = function () { FG.api.rsiTuneCpu(base, true).then(renderOpsDrawer); };
          ctrl.appendChild(bShadow); ctrl.appendChild(bApply);
          body.appendChild(ctrl);

          runs.forEach(function (r) {
            var card = mkEl("div", "ops-card");
            card.appendChild(mkEl("div", "ops-card-title", "Optimization Run #" + r.id + " [" + r.status + "] · " + r.mode));
            card.appendChild(mkEl("div", "ops-card-meta", r.target_model_id + " · Score: " + Number(r.baseline_score).toFixed(3) + " → " + Number(r.final_score).toFixed(3)));
            if (r.base_profile_id && r.status === "completed") {
              var acts = mkEl("div", "ops-card-actions");
              var bRb = mkEl("button", "btn btn-sm", "Roll Back Run");
              bRb.setAttribute("data-tip", "Roll Back Optimization|Restores the exact brain region weights active before this optimization run.");
              bRb.onclick = function () { FG.api.rsiRollback(base, r.id).then(renderOpsDrawer); };
              acts.appendChild(bRb);
              card.appendChild(acts);
            }
            body.appendChild(card);
          });
        });
      } else if (state.opsTab === "trainer") {
        renderTrainerTab(base, body, st);
      }
    }

    function saveTrainerForm() {
      try { localStorage.setItem(TRAINER_FORM_KEY, JSON.stringify(state.trainerForm)); } catch (_) {}
    }

    function activeTrainerTopic() {
      var tf = state.trainerForm;
      if (tf.topic === "__custom__") {
        return (tf.customTopic || "").trim() || "food";
      }
      if (tf.topic === "__question__") {
        return slugifyQuestionJs(tf.question) || "question-research";
      }
      return (tf.topic || "").trim() || "food";
    }

    function renderTrainerTab(base, body, st) {
      if (state.trainerLogTimer) { clearTimeout(state.trainerLogTimer); state.trainerLogTimer = null; }
      body.innerHTML = "";
      if (st) st.textContent = "Loading Brain Trainer status…";
      var manualTopicPick = false;

      var statusCard = mkEl("div", "ops-card");
      var badgeRow = document.createElement("div");
      badgeRow.style.cssText = "display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;margin-bottom:6px;";
      var leftBadge = document.createElement("div");
      leftBadge.style.cssText = "display:flex;align-items:center;gap:6px;font-weight:600;color:#f8fafc;";
      var statusDot = document.createElement("span");
      statusDot.id = "trStatusDot";
      statusDot.className = "poke-live-dot hidden";
      var statusLbl = document.createElement("span");
      statusLbl.id = "trStatusLabel";
      statusLbl.textContent = "Checking…";
      leftBadge.appendChild(statusDot);
      leftBadge.appendChild(statusLbl);
      var chipsWrap = document.createElement("div");
      chipsWrap.id = "trChipsWrap";
      chipsWrap.style.cssText = "display:flex;gap:4px;flex-wrap:wrap;";
      badgeRow.appendChild(leftBadge);
      badgeRow.appendChild(chipsWrap);
      statusCard.appendChild(badgeRow);
      var metaLine = mkEl("div", "ops-card-meta", "Loading stats…");
      metaLine.id = "trStatsMeta";
      statusCard.appendChild(metaLine);

      var btnRow = document.createElement("div");
      btnRow.className = "ops-card-actions";
      btnRow.style.marginTop = "6px";
      var bStart = mkEl("button", "btn btn-sm btn-accent", "▶ Start Trainer");
      bStart.id = "btnTrStart";
      bStart.setAttribute("data-tip", "Start Trainer|Launches or resumes the background Brain Trainer for the selected question or topic.");
      var bStop = mkEl("button", "btn btn-sm", "■ Stop Trainer");
      bStop.id = "btnTrStop";
      bStop.setAttribute("data-tip", "Stop Trainer|Cleanly stops the active trainer after saving progress; restarting resumes where it left off.");
      var bViewLive = mkEl("button", "btn btn-sm btn-accent", "👁 View Live in 3D");
      bViewLive.id = "btnTrViewLive";
      bViewLive.setAttribute("data-tip", "View Standalone Brain Live in 3D|Switches the 3D Living Brain directly to this isolated trainer workspace so you can watch its live memories, links, and growth without plugging into your Main Brain yet.");
      var bPlug = mkEl("button", "btn btn-sm", "⚡ Add Pack to Main Brain");
      bPlug.id = "btnTrPlug";
      bPlug.setAttribute("data-tip", "Add Trained Pack|Installs the latest standalone .ctxpack (with graduated playbooks) into your active Main Brain now.");
      var bRefresh = mkEl("button", "btn btn-sm", "↻ Refresh");
      bRefresh.id = "btnTrRefresh";
      btnRow.appendChild(bStart);
      btnRow.appendChild(bStop);
      btnRow.appendChild(bViewLive);
      btnRow.appendChild(bPlug);
      btnRow.appendChild(bRefresh);
      statusCard.appendChild(btnRow);
      body.appendChild(statusCard);

      var termWrap = document.createElement("div");
      termWrap.className = "poke-term-wrap";
      termWrap.style.marginTop = "0";
      termWrap.innerHTML =
        "<div class='poke-term-head'>" +
          "<span><span id='trTermDot' class='poke-live-dot hidden'></span>Trainer Monitor (<span id='trTermTopic'>food</span>)</span>" +
          "<span class='poke-term-btns'>" +
            "<label style='display:inline-flex;align-items:center;gap:4px;font-size:10px;color:#94a3b8;cursor:pointer;'><input id='trAutoScroll' type='checkbox' checked />Auto-scroll</label>" +
            "<button id='btnTrExpandLog' type='button' class='btn btn-sm'>⤢ Expand</button>" +
            "<button id='btnTrPopoutLog' type='button' class='btn btn-sm'>↗ Pop Out</button>" +
            "<button id='btnTrCopyLog' type='button' class='btn btn-sm'>Copy</button>" +
          "</span>" +
        "</div>" +
        "<pre id='trLogBox' class='poke-term' style='min-height:190px;max-height:280px;'>Loading trainer log…</pre>";
      body.appendChild(termWrap);

      var formCard = mkEl("div", "ops-card");
      formCard.innerHTML =
        "<div class='ops-card-title' style='margin-bottom:6px;'>Trainer Configuration (Hermes + Local Model)</div>" +
        "<div class='set-row' data-tip='Topic or Research Question|Choose ✨ Ask a Research Question to have the trainer survey the web, write its own curriculum, seed curiosity, and begin studying — or pick an existing preset / Custom Topic.'>" +
          "<span>Topic / Mode</span>" +
          "<select id='trTopicSelect'><option value='__question__'>✨ Ask a Research Question (Auto-Curriculum)…</option><option value='food'>food — Food (Expert Dietitian &amp; Chef)</option><option value='__custom__'>Custom Topic…</option></select>" +
        "</div>" +
        "<div id='trQuestionRow' class='hidden' style='padding:7px 0;border-bottom:1px solid rgba(255,255,255,0.06);'>" +
          "<div class='set-row' style='padding:0 0 4px 0;border-bottom:0;' data-tip='Autonomous Research Question|Type any question or open research goal. On start, the trainer surveys the web, writes its own structured curriculum JSON, anchors the question as a pinned goal, seeds opening curiosity gaps, and begins studying.|tip:Pick Research Style = Frontier for bold physics/theory, Creative for synthesis, Balanced for practical skills, or Exact for math/code.'>" +
            "<span>Research Question / Goal</span>" +
            "<span id='trQuestionSlugHint' style='font-size:10.5px;color:#94a3b8;'></span>" +
          "</div>" +
          "<textarea id='trQuestion' rows='3' placeholder='e.g. How might quantum entanglement and holographic duality explain spacetime emergence?' style='width:100%;box-sizing:border-box;background:rgba(255,255,255,0.08);border:1px solid var(--border);color:var(--text);border-radius:8px;padding:6px 8px;font:inherit;font-size:12px;resize:vertical;'></textarea>" +
        "</div>" +
        "<div id='trCustomTopicRow' class='set-row hidden' data-tip='Custom Topic Name|Enter any domain name (e.g. woodworking, sourdough, python-async). A structured curriculum is auto-generated on first run.'>" +
          "<span>Custom Topic</span>" +
          "<input id='trCustomTopic' type='text' placeholder='e.g. woodworking, longevity, rust' />" +
        "</div>" +
        "<div class='set-row' data-tip='Research Style Preset|Selects recommended Temperature, Top-P, Top-K, Sleep Temp, and Curiosity Depth for the domain. You can still tweak any number below afterward.|options:Exact (T=0.15) for math/code proofs; Balanced (T=0.35) for applied crafts; Creative (T=0.70) for synthesis; Frontier (T=0.90) for cutting-edge theory; Auto lets Phase-0 or topic JSON decide.'>" +
          "<span>Research Style</span>" +
          "<select id='trResearchProfile'>" +
            "<option value='auto'>Auto (Match Question / Topic)</option>" +
            "<option value='exact'>Exact — Math / Code / Proofs (T=0.15)</option>" +
            "<option value='balanced'>Balanced — Applied Skills (T=0.35)</option>" +
            "<option value='creative'>Creative — Synthesis (T=0.70)</option>" +
            "<option value='frontier'>Frontier — Cutting-Edge Theory (T=0.90)</option>" +
          "</select>" +
        "</div>" +
        "<div class='set-row' data-tip='Study Temperature (0.0–2.0)|Controls randomness and exploration width while Hermes researches and reasons.|up:More creative leaps, diverse hypotheses, and novel analogies (0.70–0.95 recommended for frontier theory).|down:More deterministic, precise, step-by-step derivations (0.10–0.25 recommended for math, code, and exact specs).|tip:Leave blank for Auto (inherits Research Style / topic preset).'>" +
          "<span>Study Temperature</span>" +
          "<input id='trTemp' type='number' min='0' max='2' step='0.05' placeholder='Auto' />" +
        "</div>" +
        "<div class='set-row' data-tip='Top-P / Nucleus Sampling (0.05–1.0)|Restricts token choices to the smallest vocabulary set whose cumulative probability reaches Top-P.|up:Allows wider, less common phrasing and creative conceptual leaps (0.95 for Creative/Frontier).|down:Tightens wording to high-confidence tokens only (0.80–0.90 for Exact/Balanced).|tip:Works alongside Temperature; leave blank for Auto.'>" +
          "<span>Top-P (Nucleus Sampling)</span>" +
          "<input id='trTopP' type='number' min='0.05' max='1' step='0.05' placeholder='Auto' />" +
        "</div>" +
        "<div class='set-row' data-tip='Top-K Cap (0–500)|Caps how many highest-probability next tokens the sampler may consider at each step (0 omits the cap so the server default applies).|up:Broadens vocabulary and exploratory associative branches (60–80 for Creative/Frontier).|down:Keeps word choice focused and low-variance (20–40 for Exact/Balanced).|tip:Sent in Hermes extra_body alongside Temperature and Top-P.'>" +
          "<span>Top-K Token Cap</span>" +
          "<input id='trTopK' type='number' min='0' max='500' step='5' placeholder='Auto' />" +
        "</div>" +
        "<div class='set-row' data-tip='Sleep Temperature (0.0–1.5)|Sampling temperature used during Locira Sleep consolidation when extracting atomic facts, distilling playbooks, and merging duplicates.|up:Slightly looser abstract synthesis and cross-domain linking during Sleep dreaming (0.25–0.35).|down:Crisp, strictly faithful compression with near-zero hallucinated drift (0.10–0.15).|tip:Keep Sleep Temp lower than Study Temp so creative exploration gets distilled accurately.'>" +
          "<span>Sleep Consolidation Temp</span>" +
          "<input id='trSleepTemp' type='number' min='0' max='1.5' step='0.05' placeholder='Auto' />" +
        "</div>" +
        "<div class='set-row' data-tip='Server Endpoint|OpenAI-compatible API endpoint for Hermes and Sleep consolidation (e.g. http://127.0.0.1:8000/v1).'>" +
          "<span>API Endpoint</span>" +
          "<input id='trEndpoint' type='text' placeholder='http://127.0.0.1:8000/v1' />" +
        "</div>" +
        "<div class='set-row' data-tip='Model Selector|Choose a fetched model or type any model ID served by your endpoint.'>" +
          "<span>Model</span>" +
          "<div class='set-wide-row'>" +
            "<input id='trModel' type='text' list='trModelList' placeholder='Qwen4-35B-A3B-Unbound' />" +
            "<datalist id='trModelList'></datalist>" +
            "<button id='btnTrFetchModels' type='button' class='btn btn-sm'>Fetch</button>" +
          "</div>" +
        "</div>" +
        "<div class='set-row' data-tip='Available Endpoint Models|Quick dropdown populated from Fetch Models.'>" +
          "<span>Fetched Models</span>" +
          "<select id='trModelSelect'><option value=''>Click Fetch to load models…</option></select>" +
        "</div>" +
        "<div class='set-row' data-tip='Hermes Reasoning Effort|Controls thinking depth per study turn (max/xhigh recommended for deep research).'>" +
          "<span>Reasoning Effort</span>" +
          "<select id='trReasoning'>" +
            "<option value='max'>max (Deepest)</option>" +
            "<option value='xhigh'>xhigh</option>" +
            "<option value='high'>high</option>" +
            "<option value='medium'>medium</option>" +
            "<option value='low'>low</option>" +
            "<option value='minimal'>minimal</option>" +
            "<option value='none'>none</option>" +
          "</select>" +
        "</div>" +
        "<div class='set-row' data-tip='Curiosity Depth Cap|Auto follows Research Style / topic preset; Practical keeps applied skills at 1-hop breadth-first; Deep allows 1 mechanistic follow-up; Unlimited dives freely into fundamental theory.'>" +
          "<span>Curiosity Depth</span>" +
          "<select id='trCuriosityDepth'>" +
            "<option value='auto'>Auto (Match Style / Topic)</option>" +
            "<option value='practical'>Practical (1-hop, breadth-first)</option>" +
            "<option value='deep'>Deep (Focused follow-ups)</option>" +
            "<option value='unlimited'>Unlimited (Deep Physics / Theory)</option>" +
          "</select>" +
        "</div>" +
        "<div class='set-row' data-tip='Study Minutes Per Cycle|How long Hermes searches the web and deeply thinks before running a full Locira Sleep cycle.'>" +
          "<span>Study Minutes / Cycle</span>" +
          "<input id='trStudyMin' type='number' min='0.5' max='240' step='0.5' />" +
        "</div>" +
        "<div class='set-row' data-tip='Max Turns Per Cycle|Maximum Hermes tool/reasoning turns allowed in one study session.'>" +
          "<span>Max Turns / Cycle</span>" +
          "<input id='trMaxTurns' type='number' min='1' max='200' step='1' />" +
        "</div>" +
        "<div class='set-row' data-tip='Cooldown Between Cycles (Seconds)|Short pause after Sleep + Sync before starting the next study cycle.'>" +
          "<span>Cooldown (Seconds)</span>" +
          "<input id='trCooldown' type='number' min='0' max='3600' step='5' />" +
        "</div>" +
        "<div class='set-row' data-tip='Max Cycles (0 = Continuous)|Set to 0 to keep training every cycle until you press Stop, or enter a fixed cycle count.'>" +
          "<span>Max Cycles (0 = Forever)</span>" +
          "<input id='trMaxCycles' type='number' min='0' max='10000' step='1' />" +
        "</div>" +
        "<div class='set-row' data-tip='Nightly Schedule Window|Optional local HH:MM-HH:MM window (e.g. 22:00-07:00). Leave blank to train anytime until stopped.'>" +
          "<span>Nightly Schedule</span>" +
          "<input id='trSchedule' type='text' placeholder='Blank = always, or 22:00-07:00' />" +
        "</div>" +
        "<div class='set-row' data-tip='Main Brain Integration|Sub-Brain Plugin installs into an isolated tag-routed sub-brain; Merge writes directly into your active Main Brain.'>" +
          "<span>Main Brain Plug Mode</span>" +
          "<select id='trPlugMode'>" +
            "<option value='sub-brain'>Sub-Brain Plugin (Tag-Routed)</option>" +
            "<option value='merge'>Merge Directly</option>" +
          "</select>" +
        "</div>" +
        "<div class='set-row' data-tip='Auto-Plug After Each Sleep|Off (default) trains completely separately in trainer/packs/ until you click Add Pack to Main Brain.'>" +
          "<span>Auto-Plug Every Cycle (Off = Standalone)</span>" +
          "<input id='trAutoPlug' type='checkbox' />" +
        "</div>";
      body.appendChild(formCard);

      var tf = state.trainerForm;
      function updateQuestionSlugHint() {
        var hint = $("trQuestionSlugHint");
        if (!hint) return;
        var derived = slugifyQuestionJs(tf.question);
        hint.textContent = derived ? ("slug: " + derived) : "type question to generate curriculum";
      }
      function syncFormToDom() {
        if ($("trTopicSelect")) {
          var sel = $("trTopicSelect");
          var hasOpt = Array.from(sel.options).some(function (o) { return o.value === tf.topic; });
          if (!hasOpt && tf.topic && tf.topic !== "__custom__" && tf.topic !== "__question__") {
            var o = document.createElement("option");
            o.value = tf.topic; o.textContent = tf.topic;
            sel.insertBefore(o, sel.lastElementChild);
          }
          sel.value = tf.topic || "food";
        }
        if ($("trQuestionRow")) $("trQuestionRow").classList.toggle("hidden", tf.topic !== "__question__");
        if ($("trQuestion")) $("trQuestion").value = tf.question || "";
        updateQuestionSlugHint();
        if ($("trCustomTopicRow")) $("trCustomTopicRow").classList.toggle("hidden", tf.topic !== "__custom__");
        if ($("trCustomTopic")) $("trCustomTopic").value = tf.customTopic || "";
        if ($("trResearchProfile")) $("trResearchProfile").value = tf.researchProfile || "auto";
        if ($("trTemp")) $("trTemp").value = (tf.temperature !== undefined && tf.temperature !== null) ? String(tf.temperature) : "";
        if ($("trTopP")) $("trTopP").value = (tf.topP !== undefined && tf.topP !== null) ? String(tf.topP) : "";
        if ($("trTopK")) $("trTopK").value = (tf.topK !== undefined && tf.topK !== null) ? String(tf.topK) : "";
        if ($("trSleepTemp")) $("trSleepTemp").value = (tf.sleepTemperature !== undefined && tf.sleepTemperature !== null) ? String(tf.sleepTemperature) : "";
        if ($("trEndpoint")) $("trEndpoint").value = tf.endpoint || "http://127.0.0.1:8000/v1";
        if ($("trModel")) $("trModel").value = tf.model || "Qwen4-35B-A3B-Unbound";
        if ($("trReasoning")) $("trReasoning").value = tf.reasoning || "max";
        if ($("trCuriosityDepth")) $("trCuriosityDepth").value = tf.curiosityDepth || "auto";
        if ($("trStudyMin")) $("trStudyMin").value = String(tf.studyMinutes != null ? tf.studyMinutes : 10);
        if ($("trMaxTurns")) $("trMaxTurns").value = String(tf.maxTurns != null ? tf.maxTurns : 40);
        if ($("trCooldown")) $("trCooldown").value = String(tf.cooldownSecs != null ? tf.cooldownSecs : 15);
        if ($("trMaxCycles")) $("trMaxCycles").value = String(tf.maxCycles != null ? tf.maxCycles : 0);
        if ($("trSchedule")) $("trSchedule").value = tf.schedule || "";
        if ($("trPlugMode")) $("trPlugMode").value = tf.plugMode || "sub-brain";
        if ($("trAutoPlug")) $("trAutoPlug").checked = !!tf.autoPlug;
        if ($("trTermTopic")) $("trTermTopic").textContent = activeTrainerTopic();
      }
      function readDomToForm() {
        if ($("trTopicSelect")) tf.topic = $("trTopicSelect").value;
        if ($("trQuestion")) tf.question = $("trQuestion").value;
        updateQuestionSlugHint();
        if ($("trCustomTopic")) tf.customTopic = $("trCustomTopic").value;
        if ($("trResearchProfile")) tf.researchProfile = $("trResearchProfile").value || "auto";
        if ($("trTemp")) tf.temperature = $("trTemp").value.trim();
        if ($("trTopP")) tf.topP = $("trTopP").value.trim();
        if ($("trTopK")) tf.topK = $("trTopK").value.trim();
        if ($("trSleepTemp")) tf.sleepTemperature = $("trSleepTemp").value.trim();
        if ($("trEndpoint")) tf.endpoint = $("trEndpoint").value.trim();
        if ($("trModel")) tf.model = $("trModel").value.trim();
        if ($("trReasoning")) tf.reasoning = $("trReasoning").value;
        if ($("trCuriosityDepth")) tf.curiosityDepth = $("trCuriosityDepth").value || "auto";
        if ($("trStudyMin")) tf.studyMinutes = parseFloat($("trStudyMin").value) || 10;
        if ($("trMaxTurns")) tf.maxTurns = parseInt($("trMaxTurns").value, 10) || 40;
        if ($("trCooldown")) {
          var cd = parseInt($("trCooldown").value, 10);
          tf.cooldownSecs = isFinite(cd) ? cd : 15;
        }
        if ($("trMaxCycles")) {
          var mc = parseInt($("trMaxCycles").value, 10);
          tf.maxCycles = isFinite(mc) ? mc : 0;
        }
        if ($("trSchedule")) tf.schedule = $("trSchedule").value.trim();
        if ($("trPlugMode")) tf.plugMode = $("trPlugMode").value;
        if ($("trAutoPlug")) tf.autoPlug = !!$("trAutoPlug").checked;
        if ($("trTermTopic")) $("trTermTopic").textContent = activeTrainerTopic();
        saveTrainerForm();
      }
      syncFormToDom();

      function populateModelSelect(models) {
        state.trainerModels = models || [];
        var dl = $("trModelList");
        var sel = $("trModelSelect");
        if (dl) {
          dl.innerHTML = "";
          state.trainerModels.forEach(function (m) {
            var opt = document.createElement("option");
            opt.value = m;
            dl.appendChild(opt);
          });
        }
        if (sel) {
          sel.innerHTML = "";
          if (!state.trainerModels.length) {
            var emptyOpt = document.createElement("option");
            emptyOpt.value = ""; emptyOpt.textContent = "No models returned — type model ID above";
            sel.appendChild(emptyOpt);
          } else {
            state.trainerModels.forEach(function (m) {
              var opt = document.createElement("option");
              opt.value = m; opt.textContent = m;
              sel.appendChild(opt);
            });
            if (tf.model && state.trainerModels.indexOf(tf.model) !== -1) {
              sel.value = tf.model;
            }
          }
        }
      }

      function fetchTrainerModels(quiet) {
        readDomToForm();
        if (!quiet && st) st.textContent = "Fetching models from " + tf.endpoint + "…";
        FG.api.trainerFetchModels(base, tf.endpoint).then(function (r) {
          if (r && r.ok && Array.isArray(r.models)) {
            populateModelSelect(r.models);
            if (!quiet && st) st.textContent = "Loaded " + r.models.length + " model(s) from endpoint.";
          } else if (!quiet && st) {
            st.textContent = "Model fetch error: " + ((r && r.error) || "unreachable");
          }
        });
      }

      if ($("trQuestion")) {
        $("trQuestion").oninput = function () {
          tf.question = $("trQuestion").value;
          updateQuestionSlugHint();
          if ($("trTermTopic")) $("trTermTopic").textContent = activeTrainerTopic();
        };
      }
      if ($("trResearchProfile")) {
        $("trResearchProfile").onchange = function () {
          var prof = $("trResearchProfile").value || "auto";
          tf.researchProfile = prof;
          var preset = RESEARCH_PROFILE_PRESETS[prof];
          if (preset) {
            tf.temperature = preset.temperature;
            tf.topP = preset.topP;
            tf.topK = preset.topK;
            tf.sleepTemperature = preset.sleepTemperature;
            tf.curiosityDepth = preset.curiosityDepth;
          } else {
            tf.temperature = "";
            tf.topP = "";
            tf.topK = "";
            tf.sleepTemperature = "";
            tf.curiosityDepth = "auto";
          }
          syncFormToDom();
          saveTrainerForm();
        };
      }

      [
        "trTopicSelect", "trQuestion", "trCustomTopic", "trTemp", "trTopP", "trTopK", "trSleepTemp",
        "trEndpoint", "trModel", "trReasoning", "trCuriosityDepth", "trStudyMin",
        "trMaxTurns", "trCooldown", "trMaxCycles", "trSchedule", "trPlugMode", "trAutoPlug"
      ].forEach(function (id) {
        var el = $(id);
        if (!el) return;
        el.onchange = function () {
          if (id === "trTopicSelect" || id === "trCustomTopic" || id === "trQuestion") {
            manualTopicPick = true;
          }
          readDomToForm();
          if (id === "trTopicSelect" || id === "trCustomTopic" || id === "trQuestion") {
            if ($("trQuestionRow")) $("trQuestionRow").classList.toggle("hidden", tf.topic !== "__question__");
            if ($("trCustomTopicRow")) $("trCustomTopicRow").classList.toggle("hidden", tf.topic !== "__custom__");
            pollTrainerOnce();
          }
        };
      });
      if ($("trModelSelect")) {
        $("trModelSelect").onchange = function () {
          var v = $("trModelSelect").value;
          if (v && $("trModel")) {
            $("trModel").value = v;
            readDomToForm();
          }
        };
      }
      if ($("btnTrFetchModels")) $("btnTrFetchModels").onclick = function () { fetchTrainerModels(false); };

      if ($("btnTrExpandLog")) {
        $("btnTrExpandLog").onclick = function () {
          openLogModal({ type: "trainer", topic: activeTrainerTopic(), title: "Brain Trainer Log · " + activeTrainerTopic() });
        };
      }
      if ($("btnTrPopoutLog")) {
        $("btnTrPopoutLog").onclick = function () {
          openLogPopout({ type: "trainer", topic: activeTrainerTopic(), title: "Brain Trainer Log · " + activeTrainerTopic() });
        };
      }
      if ($("btnTrCopyLog")) {
        $("btnTrCopyLog").onclick = function () {
          var box = $("trLogBox");
          if (box && navigator.clipboard && navigator.clipboard.writeText) {
            navigator.clipboard.writeText(box.textContent || "");
            if (st) st.textContent = "Copied trainer log to clipboard.";
          }
        };
      }

      function parseOptNum(raw) {
        var s = String(raw == null ? "" : raw).trim();
        if (!s) return null;
        var n = parseFloat(s);
        return isFinite(n) ? n : null;
      }
      function parseOptInt(raw) {
        var s = String(raw == null ? "" : raw).trim();
        if (!s) return null;
        var n = parseInt(s, 10);
        return isFinite(n) ? n : null;
      }

      bStart.onclick = function () {
        readDomToForm();
        manualTopicPick = true;
        var isQuestionMode = tf.topic === "__question__";
        var qText = (tf.question || "").trim();
        if (isQuestionMode && qText.length < 5) {
          if (st) st.textContent = "Enter a research question (at least 5 characters) first.";
          if ($("trQuestion")) $("trQuestion").focus();
          return;
        }
        var topic = isQuestionMode ? "__question__" : activeTrainerTopic();
        if (st) {
          st.textContent = isQuestionMode
            ? ("Launching question trainer ('" + activeTrainerTopic() + "')…")
            : ("Starting '" + topic + "' brain trainer…");
        }
        bStart.disabled = true;
        FG.api.trainerStart(base, {
          topic: topic,
          question: isQuestionMode ? qText : "",
          model: tf.model,
          endpoint: tf.endpoint,
          reasoning: tf.reasoning,
          research_profile: tf.researchProfile || "auto",
          curiosity_depth: tf.curiosityDepth || "auto",
          temperature: parseOptNum(tf.temperature),
          top_p: parseOptNum(tf.topP),
          top_k: parseOptInt(tf.topK),
          sleep_temperature: parseOptNum(tf.sleepTemperature),
          study_minutes: tf.studyMinutes,
          max_turns: tf.maxTurns,
          cooldown_secs: tf.cooldownSecs,
          max_cycles: tf.maxCycles,
          schedule: tf.schedule,
          plug_mode: tf.plugMode,
          auto_plug: !!tf.autoPlug,
        }).then(function (r) {
          if (!r || !r.ok) {
            if (st) st.textContent = "Start failed: " + ((r && r.error) || "unknown error");
            bStart.disabled = false;
            return;
          }
          if (isQuestionMode && r.slug) {
            tf.topic = r.slug;
            syncFormToDom();
            saveTrainerForm();
          }
          if (st) st.textContent = (r.output || ("Started '" + (r.slug || topic) + "' trainer.")).split("\n")[0];
          pollTrainerOnce();
        });
      };

      bStop.onclick = function () {
        readDomToForm();
        var topic = activeTrainerTopic();
        if (st) st.textContent = "Stopping '" + topic + "' brain trainer…";
        bStop.disabled = true;
        FG.api.trainerStop(base, topic).then(function (r) {
          if (!r || !r.ok) {
            if (st) st.textContent = "Stop failed: " + ((r && r.error) || "unknown error");
          } else if (st) {
            st.textContent = r.output || ("Stopped '" + topic + "'.");
          }
          pollTrainerOnce();
        });
      };

      bViewLive.onclick = function () {
        readDomToForm();
        var topic = activeTrainerTopic();
        var targetBrain = "trainer:" + topic;
        if (st) st.textContent = "Switching 3D Brain to live trainer '" + topic + "'…";
        refreshBrainsList().then(function () {
          var found = (state.brains || []).some(function (b) { return b.id === targetBrain; });
          if (!found) {
            if (st) st.textContent = "Trainer brain '" + topic + "' has no workspace items yet (wait for Cycle #1 init).";
            return;
          }
          return switchBrain(targetBrain).then(function () {
            if (st) st.textContent = "Now viewing standalone trainer '" + topic + "' live in 3D.";
          });
        });
      };

      bPlug.onclick = function () {
        readDomToForm();
        var topic = activeTrainerTopic();
        if (st) st.textContent = "Adding '" + topic + "' pack to Main Brain (" + (tf.plugMode || "sub-brain") + ")…";
        bPlug.disabled = true;
        FG.api.trainerPlug(base, {
          topic: topic,
          mode: tf.plugMode || "sub-brain",
          trust_pack: true,
        }).then(function (r) {
          bPlug.disabled = false;
          if (!r || !r.ok) {
            if (st) st.textContent = "Plug failed: " + ((r && r.error) || "unknown error");
            return;
          }
          if (st) {
            st.textContent = "Plugged '" + (r.name || r.pack_id || topic) + "': +" +
              (r.imported || 0) + " new/upgraded, " + (r.skipped || 0) + " skipped, " +
              (r.reindexed || 0) + " embedded.";
          }
          refreshProjectsList().then(function () {
            if (r.project_uid && r.mode === "sub-brain") {
              var next = FG.api.getActiveLayers();
              if (next.indexOf(r.project_uid) === -1) next.push(r.project_uid);
              applyActiveLayers(next);
            } else {
              loadBrain(state.filters.priv);
            }
          });
        });
      };

      bRefresh.onclick = function () { pollTrainerOnce(); };

      function applyTrainerSnapshot(statusRes, logRes) {
        if (!$("opsDrawer") || $("opsDrawer").classList.contains("hidden") || state.opsTab !== "trainer") return;
        var sel = $("trTopicSelect");
        var topicsList = (statusRes && Array.isArray(statusRes.topics)) ? statusRes.topics : [];
        var trainers = (statusRes && Array.isArray(statusRes.trainers)) ? statusRes.trainers : [];

        // On initial open, if saved topic is idle and another trainer is actively running, focus the live one.
        if (!manualTopicPick && tf.topic !== "__question__" && tf.topic !== "__custom__") {
          var savedSlug = activeTrainerTopic().toLowerCase();
          var savedInfo = trainers.find(function (t) { return (t.slug || "").toLowerCase() === savedSlug; });
          var firstRunning = trainers.find(function (t) { return t.running; });
          if (firstRunning && (!savedInfo || !savedInfo.running)) {
            manualTopicPick = true;
            tf.topic = firstRunning.slug;
            syncFormToDom();
            saveTrainerForm();
            pollTrainerOnce();
            return true;
          }
          manualTopicPick = true;
        }

        if (sel && statusRes && Array.isArray(statusRes.topics)) {
          var prevVal = tf.topic || "food";
          sel.innerHTML = "";
          var qOpt = document.createElement("option");
          qOpt.value = "__question__";
          qOpt.textContent = "✨ Ask a Research Question (Auto-Curriculum)…";
          sel.appendChild(qOpt);
          topicsList.forEach(function (tp) {
            var opt = document.createElement("option");
            opt.value = tp.slug;
            opt.textContent = tp.slug + " — " + (tp.name || tp.slug) + " (" + (tp.module_count || 0) + " modules)";
            sel.appendChild(opt);
          });
          var cust = document.createElement("option");
          cust.value = "__custom__";
          cust.textContent = "Custom Topic…";
          sel.appendChild(cust);
          if (Array.from(sel.options).some(function (o) { return o.value === prevVal; })) {
            sel.value = prevVal;
          }
        }

        var curSlug = activeTrainerTopic().toLowerCase();
        var curInfo = trainers.find(function (t) { return (t.slug || "").toLowerCase() === curSlug; }) || null;
        var curTopicMeta = topicsList.find(function (t) { return (t.slug || "").toLowerCase() === curSlug; }) || null;
        var running = !!((logRes && logRes.running) || (curInfo && curInfo.running));
        var pid = (logRes && logRes.pid) || (curInfo && curInfo.pid) || null;

        if ($("trStatusDot")) $("trStatusDot").classList.toggle("hidden", !running);
        if ($("trTermDot")) $("trTermDot").classList.toggle("hidden", !running);
        if ($("trStatusLabel")) {
          $("trStatusLabel").textContent = running
            ? ("RUNNING · " + curSlug + (pid ? (" (PID " + pid + ")") : ""))
            : ("STOPPED · " + curSlug);
        }
        bStart.disabled = running;
        bStop.disabled = !running;

        if ($("trChipsWrap")) {
          var cw = $("trChipsWrap");
          cw.innerHTML = "";
          trainers.forEach(function (tr) {
            var chip = mkEl("button", "btn btn-sm" + ((tr.slug === curSlug) ? " btn-accent" : ""), (tr.running ? "● " : "") + tr.slug + " (c" + (tr.cycle || 0) + ")");
            chip.onclick = function () {
              manualTopicPick = true;
              tf.topic = tr.slug;
              saveTrainerForm();
              syncFormToDom();
              pollTrainerOnce();
            };
            cw.appendChild(chip);
          });
        }

        if ($("trStatsMeta")) {
          if (statusRes && statusRes.available === false) {
            $("trStatsMeta").textContent = "trainer/brain_trainer.py not found in workspace.";
          } else if (curInfo) {
            var lst = curInfo.last_stats || {};
            var kb = curInfo.pack_bytes ? Math.max(1, Math.round(curInfo.pack_bytes / 1024)) + " KB" : "no pack yet";
            var act = curInfo.active_settings || curTopicMeta || {};
            var profTxt = act.research_profile ? (" · Style: " + act.research_profile) : "";
            var sampTxt = (act.temperature != null)
              ? (" (T=" + act.temperature + ", p=" + (act.top_p != null ? act.top_p : "-") + ", k=" + (act.top_k != null ? act.top_k : "-") + ", sleep=" + (act.sleep_temperature != null ? act.sleep_temperature : "-") + ")")
              : "";
            $("trStatsMeta").textContent =
              "Cycles: " + (curInfo.cycle || 0) +
              " · Modules: " + (curInfo.covered_modules || 0) +
              " · Items: " + (lst.items || 0) +
              " · Links: " + (lst.links || 0) +
              " · Pack: " + kb + profTxt + sampTxt;
          } else {
            var presetTxt = (curTopicMeta && curTopicMeta.research_profile)
              ? (" · Preset: " + curTopicMeta.research_profile + " (T=" + curTopicMeta.temperature + ")")
              : "";
            $("trStatsMeta").textContent = "Not trained yet — click ▶ Start Trainer to initialize '" + curSlug + "'." + presetTxt;
          }
        }

        if (st && statusRes && statusRes.ok) {
          var activeCount = trainers.filter(function (t) { return t.running; }).length;
          st.textContent = activeCount > 0
            ? (activeCount + " trainer(s) active · Monitoring '" + curSlug + "'")
            : ("Brain Trainer ready · '" + curSlug + "' idle");
        }

        var box = $("trLogBox");
        if (box && logRes) {
          var nearBottom = (box.scrollHeight - box.scrollTop - box.clientHeight) < 40;
          var txt = logRes.log || (running ? "Trainer starting up… waiting for log output." : "No trainer log yet for '" + curSlug + "'.");
          var changed = box.textContent !== txt;
          if (changed) box.textContent = txt;
          var autoChk = $("trAutoScroll");
          if (autoChk && autoChk.checked && (changed || nearBottom)) {
            box.scrollTop = box.scrollHeight;
          }
        }
        return running;
      }

      function pollTrainerOnce() {
        if (!$("opsDrawer") || $("opsDrawer").classList.contains("hidden") || state.opsTab !== "trainer") return;
        if (state.trainerLogTimer) { clearTimeout(state.trainerLogTimer); state.trainerLogTimer = null; }
        var topic = activeTrainerTopic();
        Promise.all([
          FG.api.trainerStatus(base),
          FG.api.trainerLog(base, topic, 400),
        ]).then(function (pair) {
          var isRun = applyTrainerSnapshot(pair[0], pair[1]);
          if (!$("opsDrawer") || $("opsDrawer").classList.contains("hidden") || state.opsTab !== "trainer") return;
          state.trainerLogTimer = setTimeout(pollTrainerOnce, isRun ? 1500 : 4000);
        });
      }

      fetchTrainerModels(true);
      pollTrainerOnce();
    }

    if ($("btnRecordDemo")) {
      $("btnRecordDemo").onclick = function () {
        if (!FG.recorder) return;
        FG.recorder.toggle($("universeCanvas"), 15, function (recording, msg) {
          $("btnRecordDemo").classList.toggle("recording", recording);
          $("btnRecordDemo").textContent = recording ? "■ Stop Video" : "● Record Video";
          if (msg) setFiringStatus(msg, recording ? "active" : "idle");
        });
      };
    }

    if ($("btnOpsDrawer")) {
      $("btnOpsDrawer").onclick = function () {
        $("opsDrawer").classList.toggle("hidden");
        if (!$("opsDrawer").classList.contains("hidden")) {
          if ($("settingsMenu")) $("settingsMenu").classList.add("hidden");
          renderPopup(null);
          renderOpsDrawer();
        } else {
          if (state.opsPollTimer) { clearTimeout(state.opsPollTimer); state.opsPollTimer = null; }
          if (state.pokeLogTimer) { clearTimeout(state.pokeLogTimer); state.pokeLogTimer = null; }
          if (state.trainerLogTimer) { clearTimeout(state.trainerLogTimer); state.trainerLogTimer = null; }
        }
      };
    }
    if ($("btnTrainerQuick")) {
      $("btnTrainerQuick").onclick = function () {
        setUiMode(true);
        if ($("controlPanel")) $("controlPanel").classList.remove("hidden");
        setPanelTab("trainer");
      };
    }
    if ($("btnCloseOps")) $("btnCloseOps").onclick = function () {
      if (state.opsPollTimer) { clearTimeout(state.opsPollTimer); state.opsPollTimer = null; }
      if (state.pokeLogTimer) { clearTimeout(state.pokeLogTimer); state.pokeLogTimer = null; }
      if (state.trainerLogTimer) { clearTimeout(state.trainerLogTimer); state.trainerLogTimer = null; }
      $("opsDrawer").classList.add("hidden");
    };
    if ($("tabOpsPokes")) $("tabOpsPokes").onclick = function () { setOpsTabActive("pokes"); };
    if ($("tabOpsDiscoveries")) $("tabOpsDiscoveries").onclick = function () { setOpsTabActive("discoveries"); };
    if ($("tabOpsSelf")) $("tabOpsSelf").onclick = function () { setOpsTabActive("self"); };
    if ($("tabOpsSim")) $("tabOpsSim").onclick = function () { setOpsTabActive("sim"); };
    if ($("tabOpsRsi")) $("tabOpsRsi").onclick = function () { setOpsTabActive("rsi"); };
    if ($("tabOpsTrainer")) $("tabOpsTrainer").onclick = function () { setOpsTabActive("trainer"); };
    if ($("chkDemoMode")) {
      $("chkDemoMode").onchange = function () {
        FG.demoMode = !!$("chkDemoMode").checked;
        state.settings.defDemoRedact = FG.demoMode;
        if ($("setDefDemoRedact")) $("setDefDemoRedact").checked = FG.demoMode;
        saveSettingsLocal();
        if (!$("opsDrawer").classList.contains("hidden")) renderOpsDrawer();
      };
    }
    if ($("fAsOf")) {
      $("fAsOf").onchange = function () {
        var val = $("fAsOf").value;
        if (val) {
          var ts = Math.floor(new Date(val + "T23:59:59Z").getTime() / 1000);
          state.filters.asOf = isFinite(ts) ? ts : null;
          $("btnClearAsOf").classList.remove("hidden");
        } else {
          state.filters.asOf = null;
          $("btnClearAsOf").classList.add("hidden");
        }
        loadBrain(state.filters.priv);
      };
    }
    if ($("btnClearAsOf")) {
      $("btnClearAsOf").onclick = function () {
        state.filters.asOf = null;
        if ($("fAsOf")) $("fAsOf").value = "";
        $("btnClearAsOf").classList.add("hidden");
        loadBrain(state.filters.priv);
      };
    }

    // Retrace Drawer & Unified Cinema Bar wiring
    if ($("btnRetraceDrawer")) {
      $("btnRetraceDrawer").onclick = function () {
        $("retraceDrawer").classList.toggle("hidden");
        if (!$("retraceDrawer").classList.contains("hidden")) {
          var hasTrace = !!(state.retrace && state.retrace.hasTrace && state.retrace.hasTrace());
          setRetraceDrawerView(hasTrace ? "detail" : "list");
          loadTraces();
        }
      };
    }
    if ($("btnCloseRetrace")) {
      $("btnCloseRetrace").onclick = function () { $("retraceDrawer").classList.add("hidden"); };
    }
    if ($("btnRetraceBack")) {
      $("btnRetraceBack").onclick = function () { setRetraceDrawerView("list"); };
    }
    if ($("btnRetraceResumeDetail")) {
      $("btnRetraceResumeDetail").onclick = function () { setRetraceDrawerView("detail"); };
    }
    if ($("btnRetraceClear")) {
      $("btnRetraceClear").onclick = function () { exitRetraceSession(); };
    }
    if ($("btnRefreshTraces")) {
      $("btnRefreshTraces").onclick = function () { loadTraces(); };
    }
    if ($("rtFilter")) {
      $("rtFilter").oninput = function () { renderRetraceList(); };
    }
    function toggleRidePlay() {
      if (!state.retrace) return;
      if (!state.retrace.hasTrace()) {
        if (state.traces.length) selectRetraceCall(state.traces[0], true);
        return;
      }
      state.retrace.togglePlay();
    }
    if ($("rtBarPlay")) $("rtBarPlay").onclick = toggleRidePlay;
    if ($("rtBarStop")) {
      $("rtBarStop").onclick = function () {
        if (state.retrace) state.retrace.stop();
      };
    }
    if ($("rtBarCam")) {
      $("rtBarCam").onclick = function () {
        if (!state.retrace) return;
        var st = state.retrace.getStatus();
        state.retrace.setCameraMode(st.cameraMode === "ride" ? "orbit" : "ride");
      };
    }
    if ($("rtBarLines")) {
      $("rtBarLines").onclick = function () {
        if (!state.retrace) return;
        state.retrace.toggleInternLines();
        syncRetraceControls();
      };
    }
    if ($("rtBarLoop")) {
      $("rtBarLoop").onclick = function () {
        if (!state.retrace) return;
        state.retrace.setLoop(!state.retrace.getStatus().loop);
      };
    }
    if ($("rtBarMute")) {
      $("rtBarMute").onclick = function () {
        if (!state.retrace) return;
        state.retrace.setMuted(!state.retrace.getStatus().muted);
      };
    }
    if ($("rtBarDrawer")) {
      $("rtBarDrawer").onclick = function () {
        if (!$("retraceDrawer")) return;
        $("retraceDrawer").classList.toggle("hidden");
        if (!$("retraceDrawer").classList.contains("hidden")) {
          var hasTrace = !!(state.retrace && state.retrace.hasTrace && state.retrace.hasTrace());
          setRetraceDrawerView(hasTrace ? "detail" : "list");
          loadTraces();
        }
      };
    }
    if ($("rtBarExit")) {
      $("rtBarExit").onclick = function () { exitRetraceSession(); };
    }
    if ($("rtScrub")) {
      $("rtScrub").oninput = function (e) {
        if (state.retrace) state.retrace.seek(Number(e.target.value) / 1000);
      };
    }
    if ($("rtSpeedSlider")) {
      $("rtSpeedSlider").oninput = function (e) {
        if (state.retrace) state.retrace.setSpeed(Number(e.target.value));
      };
    }
    if ($("rtBarCenter")) {
      $("rtBarCenter").onclick = function () {
        if (state.retrace && state.retrace.recenterViewOffset) state.retrace.recenterViewOffset();
      };
    }
    if ($("navZoomSlider")) {
      $("navZoomSlider").oninput = function (e) {
        var pct = Number(e.target.value) / 100.0;
        if (state.retrace && state.retrace.isDrivingDesktopCamera && state.retrace.isDrivingDesktopCamera()) {
          var bo = 0.45 + pct * (4.5 - 0.45);
          state.retrace.setRideBackoff(bo);
        } else if (brain && brain.setZoomNorm) {
          brain.setZoomNorm(pct);
        }
        syncNavbarZoom();
      };
    }

    // Unified Apple/DJI Control Panel, Simple/Advanced Modes, Dream Lab & Collision Audit
    function setUiMode(isAdv) {
      document.body.classList.toggle("ui-advanced", !!isAdv);
      if ($("btnModeSimple")) $("btnModeSimple").classList.toggle("active", !isAdv);
      if ($("btnModeAdvanced")) $("btnModeAdvanced").classList.toggle("active", !!isAdv);
      try { localStorage.setItem("locira-ui-mode", isAdv ? "advanced" : "simple"); } catch (_) {}
      if (!isAdv) {
        var curTab = document.querySelector(".cp-tab.active");
        var tabName = curTab ? curTab.getAttribute("data-cp-tab") : "explore";
        if (tabName === "dreamlab" || tabName === "trainer" || tabName === "retrace" || tabName === "brains") {
          setPanelTab("explore");
        }
      }
    }

    function mountOpsInto(hostId, opsTabName) {
      var host = $(hostId);
      var drawer = $("opsDrawer");
      if (host && drawer && drawer.parentNode !== host) {
        host.appendChild(drawer);
      }
      if (drawer) drawer.classList.remove("hidden");
      if (opsTabName) setOpsTabActive(opsTabName);
    }

    function resolveDreamBase() {
      return (state.data && state.data.baseUrl) ||
        (window.location && /^https?:/.test(window.location.origin) ? window.location.origin : "");
    }

    function loadDreamProposals() {
      var list = $("dreamProposalsList");
      var st = $("dreamProposalsStatus");
      var base = resolveDreamBase();
      if (!list) return;
      if (!base) {
        list.innerHTML = '<div class="set-status">Live server required for Dream proposals.</div>';
        return;
      }
      if (st) st.textContent = "Loading pending proposals…";
      FG.api.dreamProposals(base, "pending").then(function (res) {
        var props = (res && res.proposals) || [];
        var badge = $("panelBadge");
        if (badge) {
          badge.textContent = String(props.length);
          badge.classList.toggle("hidden", props.length === 0);
        }
        if (st) st.textContent = props.length + " pending proposal(s)";
        list.innerHTML = "";
        if (!props.length) {
          list.innerHTML = '<div class="set-status">No pending Dream proposals.</div>';
          return;
        }
        props.forEach(function (p) {
          var card = document.createElement("div");
          card.className = "ops-card";
          var title = document.createElement("div");
          title.className = "ops-card-title";
          title.textContent = "#" + p.id + " · " + p.kind + " (" + p.target_store + ")";
          card.appendChild(title);

          var reason = document.createElement("div");
          reason.className = "ops-card-meta";
          reason.textContent = p.reason || "";
          card.appendChild(reason);

          if (p.kind === "repo_patch") {
            var badgeEl = document.createElement("div");
            badgeEl.style.marginBottom = "6px";
            badgeEl.innerHTML = (p.test_passed ? '<span class="pass-badge">TEST PASS</span>' : '<span class="fail-badge">TEST FAIL</span>') +
              (p.test_cmd ? ' <code style="font-size:10.5px;color:#94a3b8;">' + String(p.test_cmd).replace(/</g, "&lt;") + "</code>" : "");
            card.appendChild(badgeEl);
            if (p.diff_patch) {
              var pre = document.createElement("pre");
              pre.className = "diff-pre";
              pre.textContent = p.diff_patch;
              card.appendChild(pre);
            }
            if (p.test_output) {
              var det = document.createElement("details");
              det.innerHTML = '<summary style="cursor:pointer;font-size:11px;color:#94a3b8;">Test Output</summary>';
              var outPre = document.createElement("pre");
              outPre.className = "diff-pre";
              outPre.textContent = p.test_output;
              det.appendChild(outPre);
              card.appendChild(det);
            }
          } else {
            var preview = document.createElement("div");
            preview.style.cssText = "display:grid;grid-template-columns:1fr 1fr;gap:6px;margin:6px 0;font-size:11px;";
            var srcBox = document.createElement("div");
            srcBox.className = "cp-card";
            srcBox.style.padding = "6px 8px";
            srcBox.innerHTML = "<b>Sources</b><div>" + ((p.source_ids || []).join(", ") || "—") + "</div>";
            var propBox = document.createElement("div");
            propBox.className = "cp-card";
            propBox.style.padding = "6px 8px";
            var propTitle = (p.proposed_item && p.proposed_item.title) ? p.proposed_item.title : (p.kind === "demote_playbook" ? "Demote to Probationary" : "Proposed Update");
            propBox.innerHTML = "<b>Proposed</b><div>" + String(propTitle).replace(/</g, "&lt;") + "</div>";
            preview.appendChild(srcBox);
            preview.appendChild(propBox);
            card.appendChild(preview);
          }

          var acts = document.createElement("div");
          acts.className = "ops-card-actions";
          if (p.kind === "repo_patch") {
            var btnPatch = document.createElement("button");
            btnPatch.className = "btn btn-sm btn-accent";
            btnPatch.textContent = "Apply Patch";
            btnPatch.onclick = function () {
              FG.api.dreamApplyPatch(base, p.id).then(function () {
                loadDreamProposals();
                loadBrain(state.filters.priv);
              });
            };
            acts.appendChild(btnPatch);
          } else {
            var btnApp = document.createElement("button");
            btnApp.className = "btn btn-sm btn-accent";
            btnApp.textContent = "Approve";
            btnApp.onclick = function () {
              FG.api.dreamApprove(base, p.id).then(function () {
                loadDreamProposals();
                loadBrain(state.filters.priv);
              });
            };
            acts.appendChild(btnApp);
          }
          var btnRej = document.createElement("button");
          btnRej.className = "btn btn-sm";
          btnRej.textContent = "Reject";
          btnRej.onclick = function () {
            FG.api.dreamReject(base, p.id).then(loadDreamProposals);
          };
          acts.appendChild(btnRej);
          card.appendChild(acts);
          list.appendChild(card);
        });
      });
    }

    function loadDreamRuns() {
      var list = $("dreamRunsList");
      var base = resolveDreamBase();
      if (!list) return;
      if (!base) {
        list.innerHTML = '<div class="set-status">Live server required for Dream runs.</div>';
        return;
      }
      FG.api.dreamRuns(base).then(function (res) {
        var runs = (res && res.runs) || [];
        list.innerHTML = "";
        if (!runs.length) {
          list.innerHTML = '<div class="set-status">No Dream runs recorded yet.</div>';
          return;
        }
        runs.forEach(function (r) {
          var card = document.createElement("div");
          card.className = "ops-card";
          var ts = r.started_at ? new Date(r.started_at * 1000).toLocaleString() : "";
          card.innerHTML = '<div class="ops-card-title">Run #' + r.id + " · " + r.store_target + " (" + r.status + ')</div>' +
            '<div class="ops-card-meta">' + String(r.model || "").replace(/</g, "&lt;") + " · ops: " + (r.ops_count || 0) + " · " + ts + "</div>";
          if (r.status !== "rolled_back") {
            var acts = document.createElement("div");
            acts.className = "ops-card-actions";
            var rb = document.createElement("button");
            rb.className = "btn btn-sm";
            rb.textContent = "Rollback Run";
            rb.onclick = function () {
              FG.api.dreamRollback(base, r.id, r.store_target).then(function () {
                loadDreamRuns();
                loadBrain(state.filters.priv);
              });
            };
            acts.appendChild(rb);
            card.appendChild(acts);
          }
          list.appendChild(card);
        });
      });
    }

    function setPanelTab(tabName) {
      document.querySelectorAll(".cp-tab").forEach(function (t) {
        t.classList.toggle("active", t.getAttribute("data-cp-tab") === tabName);
      });
      document.querySelectorAll(".cp-body > .cp-pane").forEach(function (p) {
        p.classList.toggle("hidden", p.getAttribute("data-cp-pane") !== tabName);
      });
      if (tabName === "review") {
        loadDreamProposals();
      } else if (tabName === "settings") {
        if ($("settingsMenu")) $("settingsMenu").classList.remove("hidden");
        setSettingsTab(state.settingsTab);
        populateHermesProfileSelect(state.savedHermesProfile);
      } else if (tabName === "dreamlab") {
        loadDreamRuns();
      } else if (tabName === "trainer") {
        mountOpsInto("opsHostTrainer", "trainer");
      } else if (tabName === "retrace") {
        if ($("retraceDrawer")) $("retraceDrawer").classList.remove("hidden");
        loadTraces();
      } else if (tabName === "brains") {
        if ($("brainsModal")) $("brainsModal").classList.remove("hidden");
        renderBrainsModal();
      }
    }

    document.querySelectorAll(".cp-tab").forEach(function (t) {
      t.onclick = function () { setPanelTab(t.getAttribute("data-cp-tab")); };
    });

    if ($("btnModeSimple")) $("btnModeSimple").onclick = function () { setUiMode(false); };
    if ($("btnModeAdvanced")) $("btnModeAdvanced").onclick = function () { setUiMode(true); };
    if ($("btnPanelToggle")) {
      $("btnPanelToggle").onclick = function () {
        if (!$("controlPanel")) return;
        var isHidden = $("controlPanel").classList.toggle("hidden");
        if (!isHidden) {
          var active = document.querySelector(".cp-tab.active");
          setPanelTab(active ? active.getAttribute("data-cp-tab") : "explore");
        }
      };
    }

    // Review sub-pills
    function setReviewSub(mode) {
      if ($("subRevProposals")) $("subRevProposals").classList.toggle("btn-accent", mode === "proposals");
      if ($("subRevPokes")) $("subRevPokes").classList.toggle("btn-accent", mode === "pokes");
      if ($("subRevDiscoveries")) $("subRevDiscoveries").classList.toggle("btn-accent", mode === "discoveries");
      if ($("revProposalsPane")) $("revProposalsPane").classList.toggle("hidden", mode !== "proposals");
      if ($("opsHostReview")) $("opsHostReview").classList.toggle("hidden", mode === "proposals");
      if (mode === "proposals") loadDreamProposals();
      else mountOpsInto("opsHostReview", mode);
    }
    if ($("subRevProposals")) $("subRevProposals").onclick = function () { setReviewSub("proposals"); };
    if ($("subRevPokes")) $("subRevPokes").onclick = function () { setReviewSub("pokes"); };
    if ($("subRevDiscoveries")) $("subRevDiscoveries").onclick = function () { setReviewSub("discoveries"); };
    if ($("btnRefreshDreamProposals")) $("btnRefreshDreamProposals").onclick = loadDreamProposals;
    if ($("btnRefreshDreamRuns")) $("btnRefreshDreamRuns").onclick = loadDreamRuns;

    // Retrace sub-pills
    function setRetraceSub(mode) {
      if ($("subRtCalls")) $("subRtCalls").classList.toggle("btn-accent", mode === "calls");
      if ($("subRtSelf")) $("subRtSelf").classList.toggle("btn-accent", mode === "self");
      if ($("subRtSim")) $("subRtSim").classList.toggle("btn-accent", mode === "sim");
      if ($("subRtRsi")) $("subRtRsi").classList.toggle("btn-accent", mode === "rsi");
      if ($("rtDrawerHost")) $("rtDrawerHost").classList.toggle("hidden", mode !== "calls");
      if ($("opsHostRetrace")) $("opsHostRetrace").classList.toggle("hidden", mode === "calls");
      if (mode === "calls") {
        if ($("retraceDrawer")) $("retraceDrawer").classList.remove("hidden");
        loadTraces();
      } else {
        mountOpsInto("opsHostRetrace", mode);
      }
    }
    if ($("subRtCalls")) $("subRtCalls").onclick = function () { setRetraceSub("calls"); };
    if ($("subRtSelf")) $("subRtSelf").onclick = function () { setRetraceSub("self"); };
    if ($("subRtSim")) $("subRtSim").onclick = function () { setRetraceSub("sim"); };
    if ($("subRtRsi")) $("subRtRsi").onclick = function () { setRetraceSub("rsi"); };

    // Brains sub-pills
    function setBrainsSub(mode) {
      if ($("subBrManage")) $("subBrManage").classList.toggle("btn-accent", mode === "manage");
      if ($("subBrHelp")) $("subBrHelp").classList.toggle("btn-accent", mode === "help");
      if ($("brainsHostPane")) $("brainsHostPane").classList.toggle("hidden", mode !== "manage");
      if ($("helpHostPane")) $("helpHostPane").classList.toggle("hidden", mode !== "help");
      if (mode === "manage") {
        if ($("brainsModal")) $("brainsModal").classList.remove("hidden");
        renderBrainsModal();
      } else if ($("helpModal")) {
        $("helpModal").classList.remove("hidden");
        setHelpTab(state.helpTab);
      }
    }
    if ($("subBrManage")) $("subBrManage").onclick = function () { setBrainsSub("manage"); };
    if ($("subBrHelp")) $("subBrHelp").onclick = function () { setBrainsSub("help"); };

    // Collisions Only filter
    if ($("fCollisionsOnly")) {
      $("fCollisionsOnly").onchange = function (e) {
        state.filters.collisionsOnly = !!e.target.checked;
        if (state.brain && state.brain.setCollisionsOnly) {
          state.brain.setCollisionsOnly(state.filters.collisionsOnly);
        }
        applyFilters();
      };
    }

    // Run Collision Audit triggers
    function triggerCollisionAudit(statusElId, btnEl) {
      var base = resolveDreamBase();
      var stEl = $(statusElId);
      if (!base) {
        if (stEl) stEl.textContent = "Live server required.";
        return;
      }
      if (btnEl) btnEl.disabled = true;
      if (stEl) stEl.textContent = "Running topic-clustered collision audit…";
      FG.api.dreamAuditCollisions(base).then(function (r) {
        if (btnEl) btnEl.disabled = false;
        if (r && r.error) {
          if (stEl) stEl.textContent = "Audit error: " + r.error;
          return;
        }
        if (stEl) stEl.textContent = "Done — " + ((r && r.edges_upserted) || 0) + " collision edge(s) upserted.";
        loadDreamRuns();
        loadDreamProposals();
        loadBrain(state.filters.priv);
      }).catch(function (err) {
        if (btnEl) btnEl.disabled = false;
        if (stEl) stEl.textContent = "Audit failed: " + err;
      });
    }
    if ($("btnRunCollisionAudit")) $("btnRunCollisionAudit").onclick = function () { triggerCollisionAudit("collisionAuditStatus", $("btnRunCollisionAudit")); };
    if ($("btnDreamLabAudit")) $("btnDreamLabAudit").onclick = function () { triggerCollisionAudit("dreamLabStatus", $("btnDreamLabAudit")); };

    // Dream settings persistence
    if ($("setDreamEnabled")) $("setDreamEnabled").onchange = function (e) { patchStore({ "dream.enabled": !!e.target.checked }); };
    if ($("setDreamAuditEnabled")) $("setDreamAuditEnabled").onchange = function (e) { patchStore({ "dream.collision_audit_enabled": !!e.target.checked }); };
    if ($("setDreamWriteMode")) $("setDreamWriteMode").onchange = function (e) { patchStore({ "dream.project_write_mode": e.target.value }); };
    if ($("setDreamSandboxBackend")) $("setDreamSandboxBackend").onchange = function (e) { patchStore({ "dream.sandbox_backend": e.target.value }); };
    if ($("setDreamMaxConsolidations")) $("setDreamMaxConsolidations").onchange = function (e) { patchStore({ "dream.max_consolidations_per_run": Number(e.target.value) || 15 }); };

    // Restore persisted Simple/Advanced mode + load badge count
    try {
      setUiMode(localStorage.getItem("locira-ui-mode") === "advanced");
    } catch (_) {
      setUiMode(false);
    }
    state.refreshDreamProposals = loadDreamProposals;
    loadDreamProposals();
  }

  window.addEventListener("DOMContentLoaded", boot);
})();
