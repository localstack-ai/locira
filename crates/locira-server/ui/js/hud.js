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
    filters: {
      region: "all",
      type: "all",
      priv: false,
      asOf: null,
      collisionsOnly: false,
      enabledRegions: {
        pfc: true,
        hippocampus: true,
        neocortex: true,
        basal_ganglia: true,
        occipital: true,
        temporal: true,
        amygdala: true
      },
      enabledEdgeTypes: {
        contradicts: true,
        collides_at_limit: true,
        incompatible_parameterization: true,
        caveat_for: true,
        supports: true,
        causal: true,
        associative: true
      },
      solidStrings: false
    },
    pendingTrainerPullKey: null,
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
    activeBrains: [],
    projects: [],
    permanentCounts: { items: 0, links: 0 },
    activeStartupProject: null,
    hermesProfiles: [],
    harnessesData: null,
    savedHermesProfile: "",
    editingBrainId: null,
    renamingModalKey: null,
    renamingDockKey: null,
    legendPinned: false,
    activeDockTab: null,
    lastRecallBrief: null,
    topBriefPinned: false,
    topBriefHideTimer: null,
    memPopupTimer: null,
    openControlPanel: null,
    closeControlPanel: null,
    openLogModal: null,
    openLogPopout: null,
    panelSubtabs: { review: "proposals", dreamlab: "runs", settings: "dream", retrace: "calls", brains: "list" },
    curiosityCards: {},
    dismissedCuriosityKeys: {},
    curiosityPollTimer: null,
    syncDockPopover: null,
    lastRecallBrief: null,
    topBriefPinned: false,
    topBriefHideTimer: null,
    updateTopInfoBar: null,
    refreshBrainsList: null,
    refreshProjectsList: null,
    applyActiveLayers: null,
    switchBrain: null,
    updateBrainLayersLabel: null,
    refreshDebounceTimer: null,
    pendingBrainRefresh: false,
    pendingBrainRefreshEv: null,
    liveSyncTimer: null,
    settings: Object.assign({
      autoRotate: true,
      rotateSpeed: 0.08,
      showLabels: true,
      showTeam: true,
      showBoss: true,
      showInterns: true,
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

  function scheduleMemPopupAutoHide() {
    if (state.memPopupTimer) {
      clearTimeout(state.memPopupTimer);
      state.memPopupTimer = null;
    }
    var pop = $("memPopup");
    if (!pop || pop.classList.contains("hidden")) return;
    state.memPopupTimer = setTimeout(function () {
      state.memPopupTimer = null;
      var curPop = $("memPopup");
      if (!curPop || curPop.classList.contains("hidden")) return;
      if (curPop.matches(":hover")) {
        curPop.addEventListener("mouseleave", function onLeave() {
          setTimeout(function () {
            if (curPop && !curPop.matches(":hover")) renderPopup(null);
          }, 2000);
        }, { once: true });
      } else {
        renderPopup(null);
      }
    }, 30000);
  }

  function setMemPopupExpanded(expanded) {
    var pop = $("memPopup");
    if (!pop) return;
    pop.classList.toggle("is-compact", !expanded);
    if ($("popToggleExpand")) $("popToggleExpand").classList.toggle("hidden", !expanded);
    if (!pop.classList.contains("hidden")) scheduleMemPopupAutoHide();
  }

  function renderPopup(node, opts) {
    var pop = $("memPopup");
    if (!node || !node.item) {
      if (state.memPopupTimer) {
        clearTimeout(state.memPopupTimer);
        state.memPopupTimer = null;
      }
      if (pop) pop.classList.add("hidden");
      return;
    }
    var it = node.item;
    var secret = it.sensitivity === "secret";
    var regInfo = (FG.REGIONS && FG.REGIONS[it.brain_region]) || { label: it.brain_region };

    $("popBadge").textContent = regInfo.label + " · " + it.kind + (it.lesson_stage ? " (" + it.lesson_stage + ")" : "");
    $("popTitle").textContent = secret ? "[secret]" : (it.title || ("Memory #" + it.id));
    var bodyDisplay = secret
      ? "[secret — content hidden]"
      : (FG.redactText ? FG.redactText(it.text || it.snippet || "(no text)") : (it.text || it.snippet || "(no text)"));
    if ($("popPreview")) {
      $("popPreview").textContent = String(bodyDisplay).replace(/\s+/g, " ").trim().slice(0, 145);
    }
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
    setMemPopupExpanded(!!(opts && opts.expanded === true));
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
      var reg = it.brain_region || "hippocampus";
      if (state.filters.enabledRegions && state.filters.enabledRegions[reg] === false) return false;
      if (state.filters.region !== "all" && reg !== state.filters.region) return false;
      if (state.filters.type === "playbook" && it.kind !== "playbook" && it.kind !== "lesson") return false;
      if (state.filters.type === "ephemeral" && it.ephemeral !== 1) return false;
      if (state.filters.type === "pinned" && it.pinned !== 1) return false;
      if (collisionNodeIds && !collisionNodeIds[it.id]) return false;
      return true;
    });
    if (state.brain.setEnabledEdgeTypes) {
      state.brain.setEnabledEdgeTypes(state.filters.enabledEdgeTypes);
    }
    if (state.brain.setSolidStrings) {
      state.brain.setSolidStrings(!!state.filters.solidStrings);
    }
    if ($("visCount")) $("visCount").textContent = vis + " / " + (state.data.items || []).length;
    renderColorLegend();
  }

  var LEGEND_SCENE_LAYERS = [
    {
      key: "cortex",
      label: "Brain Shell",
      color: "#64748b",
      tip: "Brain Outside (Cortex Shell)|The translucent 3D outer cerebrum, cerebellum, and brainstem contour framing your memory regions.|on:Outer anatomical shell visible|off:Hide outer shell to see interior nodes unobstructed",
      icon: "<svg class='legend-svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.9' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M9.5 4.5a3.5 3.5 0 0 1 5 0 4 4 0 0 1 5 3.9 3.6 3.6 0 0 1-.4 6.9A3.5 3.5 0 0 1 14 20h-4a3.5 3.5 0 0 1-5.1-4.7 3.6 3.6 0 0 1-.4-6.9A4 4 0 0 1 9.5 4.5Z'></path><path d='M12 4.5V20'></path></svg>",
    },
    {
      key: "interns",
      label: "Interns",
      color: "#a855f7",
      tip: "Specialist Interns (7 Agents)|The 7 orbiting holographic region agents (Neocortex, Hippocampus, Basal Ganglia, Occipital, Temporal, Amygdala, Corpus Callosum) and their live tethers.|on:Show orbiting specialist agents|off:Hide interns to inspect memories alone",
      icon: "<svg class='legend-svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.9' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2'></path><circle cx='9' cy='7' r='4'></circle><path d='M22 21v-2a4 4 0 0 0-3-3.87'></path><path d='M16 3.13a4 4 0 0 1 0 7.75'></path></svg>",
    },
    {
      key: "boss",
      label: "Boss (Lead)",
      color: "#38bdf8",
      tip: "Boss — Executive Synthesis Lead|The Prefrontal Lead Researcher node that coordinates all 7 regions, reranks candidates, and assembles final recall briefs.|on:Show Boss node and executive tether|off:Hide Boss node",
      icon: "<svg class='legend-svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.9' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='m2 4 3 12h14l3-12-6 7-4-7-4 7-6-7z'></path><path d='M5 20h14'></path></svg>",
    },
  ];

  var LEGEND_REGION_TIPS = {
    pfc: "Prefrontal Cortex — Synthesis & Decisions|Holds active plans, architecture decisions, and cross-module executive syntheses.|on:Prefrontal Cortex neurons visible|off:Hidden from 3D view",
    neocortex: "Neocortex — Long-Term Semantic Knowledge|Stores consolidated permanent knowledge, skills, and verified reference facts.|on:Neocortex neurons visible|off:Hidden from 3D view",
    hippocampus: "Hippocampus — Episodic & Associative Memory|Stores recent study episodes, concepts, and semantic vector associations.|on:Hippocampus neurons visible|off:Hidden from 3D view",
    basal_ganglia: "Basal Ganglia — Playbooks & Habits|Stores procedural lessons, candidate/probationary rules, and graduated workflows.|on:Basal Ganglia neurons visible|off:Hidden from 3D view",
    occipital: "Occipital Lobe — Visual & Multimodal Media|Stores images, diagrams, screenshots, video keyframes, and OCR text embeddings.|on:Occipital Lobe neurons visible|off:Hidden from 3D view",
    temporal: "Temporal Lobe — Language & Lexicon|Stores exact terminology, notation definitions, equations, and full-text anchors.|on:Temporal Lobe neurons visible|off:Hidden from 3D view",
    amygdala: "Amygdala — Trust, Rules & Warnings|Stores safety constraints, hard rules, deadlines, failure warnings, and quarantined risks.|on:Amygdala neurons visible|off:Hidden from 3D view",
  };

  var LEGEND_EDGE_TIPS = {
    contradicts: "Contradicts (Red Line)|Two memories say opposite things — one of them is wrong or outdated.|on:Showing red conflict lines|off:Hiding red conflict lines",
    collides_at_limit: "Edge-Case Clash (Orange Line)|A rule works normally, but breaks down at an extreme case or special condition.|on:Showing orange edge-case lines|off:Hiding orange edge-case lines",
    incompatible_parameterization: "Apples vs Oranges (Pink Line)|Two memories use different scales, units, or setups, so you shouldn't mix their numbers without converting first.|on:Showing pink mismatch lines|off:Hiding pink mismatch lines",
    caveat_for: "Important Catch (Purple Line)|An extra 'watch out for this' note that changes how you should read the connected memory.|on:Showing purple catch lines|off:Hiding purple catch lines",
    supports: "Backs It Up (Green Line)|Proof, examples, or extra details that confirm the connected memory is right.|on:Showing green support lines|off:Hiding green support lines",
    causal: "Cause & Updates (Blue Line)|Shows what caused what, or when a newer memory replaced an older one.|on:Showing blue update lines|off:Hiding blue update lines",
    associative: "Related Ideas (Gray Line)|Memories about similar topics or from the same note or document.|on:Showing gray related lines|off:Hiding gray related lines",
  };

  function renderColorLegend() {
    var sceneHost = $("legendScene");
    var regHost = $("legendRegions");
    var strHost = $("legendStrings");
    if (!regHost || !strHost) return;

    if (sceneHost) {
      sceneHost.innerHTML = "";
      LEGEND_SCENE_LAYERS.forEach(function (item) {
        var isOn = true;
        if (item.key === "cortex") isOn = state.settings.showCortex !== false;
        else if (item.key === "interns") isOn = state.settings.showTeam !== false && state.settings.showInterns !== false;
        else if (item.key === "boss") isOn = state.settings.showTeam !== false && state.settings.showBoss !== false;

        var chip = document.createElement("button");
        chip.type = "button";
        chip.className = "legend-chip " + (isOn ? "is-on" : "is-off");
        chip.setAttribute("data-legend-scene", item.key);
        chip.setAttribute("aria-pressed", isOn ? "true" : "false");
        chip.setAttribute("data-tip", item.tip);
        chip.innerHTML =
          "<span style='color:" + item.color + ";display:inline-flex;'>" + item.icon + "</span>" +
          "<span>" + item.label + "</span>";
        chip.onclick = function () {
          if (item.key === "cortex") {
            state.settings.showCortex = !(state.settings.showCortex !== false);
            if ($("setShowCortex")) $("setShowCortex").checked = state.settings.showCortex;
          } else if (item.key === "interns") {
            var curI = state.settings.showTeam !== false && state.settings.showInterns !== false;
            state.settings.showInterns = !curI;
            state.settings.showTeam = !!(state.settings.showBoss !== false || state.settings.showInterns);
            if ($("setShowTeam")) $("setShowTeam").checked = state.settings.showTeam;
          } else if (item.key === "boss") {
            var curB = state.settings.showTeam !== false && state.settings.showBoss !== false;
            state.settings.showBoss = !curB;
            state.settings.showTeam = !!(state.settings.showBoss || state.settings.showInterns !== false);
            if ($("setShowTeam")) $("setShowTeam").checked = state.settings.showTeam;
          }
          saveSettingsLocal();
          renderColorLegend();
          if (state.syncDockPopover) state.syncDockPopover();
        };
        sceneHost.appendChild(chip);
      });
    }

    var items = (state.data && Array.isArray(state.data.items)) ? state.data.items : [];
    var regCounts = {};
    items.forEach(function (it) {
      if (!state.filters.priv && it.sensitivity === "private") return;
      var r = it.brain_region || "hippocampus";
      regCounts[r] = (regCounts[r] || 0) + 1;
    });

    var edgeCounts = (state.brain && state.brain.getEdgeTypeCounts) ? state.brain.getEdgeTypeCounts() : {};
    var regMap = FG.REGIONS || {};
    var edgeMap = FG.EDGE_TYPES || {};

    regHost.innerHTML = "";
    Object.keys(regMap).forEach(function (key) {
      var spec = regMap[key];
      var isOn = !state.filters.enabledRegions || state.filters.enabledRegions[key] !== false;
      var chip = document.createElement("button");
      chip.type = "button";
      chip.className = "legend-chip " + (isOn ? "is-on" : "is-off");
      chip.setAttribute("data-legend-region", key);
      chip.setAttribute("aria-pressed", isOn ? "true" : "false");
      chip.setAttribute("data-tip", LEGEND_REGION_TIPS[key] || (spec.label + "|Click to toggle this brain region ON or OFF."));
      chip.innerHTML =
        "<span class='legend-dot' style='background:" + spec.color + ";color:" + spec.color + ";'></span>" +
        "<span>" + spec.label + "</span>" +
        "<span class='legend-count'>" + (regCounts[key] || 0) + "</span>";
      chip.onclick = function () {
        state.filters.enabledRegions[key] = !isOn;
        var activeRegs = Object.keys(regMap).filter(function (k) {
          return state.filters.enabledRegions[k] !== false;
        });
        if (activeRegs.length === Object.keys(regMap).length) {
          state.filters.region = "all";
          if ($("fRegion")) $("fRegion").value = "all";
          if (state.brain && state.brain.focusRegion) state.brain.focusRegion(null);
        } else if (activeRegs.length === 1) {
          state.filters.region = activeRegs[0];
          if ($("fRegion")) $("fRegion").value = activeRegs[0];
          if (state.brain && state.brain.focusRegion) state.brain.focusRegion(activeRegs[0]);
        } else {
          state.filters.region = "all";
          if ($("fRegion")) $("fRegion").value = "all";
          if (state.brain && state.brain.focusRegion) state.brain.focusRegion(null);
        }
        applyFilters();
        if (state.syncDockPopover) state.syncDockPopover();
      };
      regHost.appendChild(chip);
    });

    strHost.innerHTML = "";
    Object.keys(edgeMap).forEach(function (key) {
      var spec = edgeMap[key];
      var isOn = !state.filters.enabledEdgeTypes || state.filters.enabledEdgeTypes[key] !== false;
      var chip = document.createElement("button");
      chip.type = "button";
      chip.className = "legend-chip " + (isOn ? "is-on" : "is-off");
      chip.setAttribute("data-legend-edge", key);
      chip.setAttribute("aria-pressed", isOn ? "true" : "false");
      chip.setAttribute("data-tip", LEGEND_EDGE_TIPS[key] || (spec.label + "|Click to toggle these connection strings ON or OFF."));
      chip.innerHTML =
        "<span class='legend-line' style='background:" + spec.color + ";color:" + spec.color + ";'></span>" +
        "<span>" + spec.label + "</span>" +
        "<span class='legend-count'>" + (edgeCounts[key] || 0) + "</span>";
      chip.onclick = function () {
        state.filters.enabledEdgeTypes[key] = !isOn;
        if (state.brain && state.brain.setEnabledEdgeTypes) {
          state.brain.setEnabledEdgeTypes(state.filters.enabledEdgeTypes);
        }
        var cKeys = ["contradicts", "collides_at_limit", "incompatible_parameterization", "caveat_for"];
        var nKeys = ["supports", "causal", "associative"];
        var onlyColl = cKeys.every(function (k) { return state.filters.enabledEdgeTypes[k] !== false; }) &&
          nKeys.every(function (k) { return state.filters.enabledEdgeTypes[k] === false; });
        if (!onlyColl && state.filters.collisionsOnly) {
          state.filters.collisionsOnly = false;
          if ($("fCollisionsOnly")) $("fCollisionsOnly").checked = false;
          if (state.brain && state.brain.setCollisionsOnly) state.brain.setCollisionsOnly(false);
          applyFilters();
          if (state.syncDockPopover) state.syncDockPopover();
          return;
        }
        renderColorLegend();
        if (state.syncDockPopover) state.syncDockPopover();
      };
      strHost.appendChild(chip);
    });

    if ($("btnSolidStrings")) {
      $("btnSolidStrings").classList.toggle("btn-accent", !!state.filters.solidStrings);
    }
    if ($("legendRailSolidInd")) {
      $("legendRailSolidInd").classList.toggle("is-on", !!state.filters.solidStrings);
    }
    if ($("btnLegendCollisions")) {
      $("btnLegendCollisions").classList.toggle("btn-accent", !!state.filters.collisionsOnly);
    }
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

  function buildFallbackBriefText(selectedIds) {
    var items = (state.data && Array.isArray(state.data.items)) ? state.data.items : [];
    var byId = {};
    items.forEach(function (it) { byId[it.id] = it; });
    var lines = [];
    (selectedIds || []).forEach(function (id) {
      var it = byId[id];
      if (!it || it.sensitivity === "secret") return;
      lines.push("- " + (it.title || ("Memory #" + id)) + " [" + (it.brain_region || "memory") + "]");
      var bodyTxt = String(it.text || it.content || "").trim();
      if (bodyTxt) lines.push("  " + bodyTxt.slice(0, 320));
    });
    return lines.join("\n");
  }

  function scheduleTopBriefAutoHide() {
    var card = $("topBriefCard");
    if (state.topBriefHideTimer) {
      clearTimeout(state.topBriefHideTimer);
      state.topBriefHideTimer = null;
    }
    if (!card || state.topBriefPinned) return;
    state.topBriefHideTimer = setTimeout(function () {
      state.topBriefHideTimer = null;
      var curCard = $("topBriefCard");
      if (state.topBriefPinned || !curCard || curCard.classList.contains("hidden")) return;
      if (curCard.matches(":hover")) {
        curCard.addEventListener("mouseleave", function onLeave() {
          setTimeout(function () {
            if (!state.topBriefPinned && curCard && !curCard.matches(":hover")) {
              curCard.classList.add("hidden");
            }
          }, 1500);
        }, { once: true });
      } else {
        curCard.classList.add("hidden");
      }
    }, 10000);
  }

  function showTopRecallBrief(rec, opts) {
    var card = $("topBriefCard");
    var titleEl = $("topBriefTitle");
    var metaEl = $("topBriefMeta");
    var contentEl = $("topBriefContent");
    var toggleBtn = $("topBriefToggleBtn");
    if (!rec) return;
    state.lastRecallBrief = rec;
    if (toggleBtn) toggleBtn.classList.remove("hidden");
    if (!card || !contentEl) return;

    if (titleEl) titleEl.textContent = rec.query ? ('Query: "' + rec.query + '"') : "Returned Memory Brief";
    if (metaEl) {
      var parts = [];
      if (rec.item_count != null) parts.push(rec.item_count + " memor" + (rec.item_count === 1 ? "y" : "ies"));
      if (rec.total_ms != null) parts.push(Number(rec.total_ms).toFixed(1) + " ms");
      metaEl.textContent = parts.join(" · ");
    }
    var txt = (rec.brief_text && String(rec.brief_text).trim())
      ? String(rec.brief_text)
      : (buildFallbackBriefText(rec.selected_ids) || "No matching public memories were returned to the LLM.");
    contentEl.textContent = txt;

    if (!opts || opts.open !== false) {
      card.classList.remove("hidden");
      scheduleTopBriefAutoHide();
    }
  }

  function findNodeForEvent(opts) {
    if (!state.brain || !opts) return null;
    if (opts.itemUid && state.brain.getNodeByUid) {
      var byUid = state.brain.getNodeByUid(opts.itemUid);
      if (byUid) return byUid;
    }
    if (opts.itemId != null && state.brain.getNodeById) {
      return state.brain.getNodeById(opts.itemId);
    }
    return null;
  }

  function showEventNotification(opts) {
    var stack = $("eventToastStack");
    if (!stack || !opts) return null;
    while (stack.children.length >= 3) {
      stack.removeChild(stack.firstChild);
    }

    var card = document.createElement("div");
    card.className = "ev-toast glass";

    var head = document.createElement("div");
    head.className = "ev-toast-head";
    var badge = document.createElement("span");
    badge.className = "ev-toast-badge" + (opts.tone ? (" is-" + opts.tone) : "");
    badge.textContent = opts.badge || "Brain Update";
    var closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "ev-toast-close";
    closeBtn.title = "Dismiss";
    closeBtn.textContent = "✕";
    head.appendChild(badge);
    head.appendChild(closeBtn);
    card.appendChild(head);

    var title = document.createElement("div");
    title.className = "ev-toast-title";
    title.textContent = opts.title || "Notification";
    card.appendChild(title);

    if (opts.summary) {
      var sum = document.createElement("div");
      sum.className = "ev-toast-summary";
      sum.textContent = opts.summary;
      card.appendChild(sum);
    }

    var hint = document.createElement("div");
    hint.className = "ev-toast-hint";
    hint.textContent = "Click to show all · disappears in 30s";
    card.appendChild(hint);

    var body = document.createElement("div");
    body.className = "ev-toast-body";
    if (opts.detail) {
      var det = document.createElement("div");
      det.textContent = opts.detail;
      body.appendChild(det);
    }
    if (opts.itemId != null || opts.itemUid) {
      var actRow = document.createElement("div");
      actRow.style.cssText = "display:flex;gap:6px;flex-wrap:wrap;margin-top:2px;";
      var bFly = document.createElement("button");
      bFly.type = "button";
      bFly.className = "btn btn-sm btn-accent";
      bFly.textContent = opts.actionLabel || "Inspect in 3D";
      bFly.onclick = function (e) {
        e.stopPropagation();
        function focusNode(nd) {
          if (!nd) return false;
          if (state.brain && state.brain.flyTo) state.brain.flyTo(nd);
          renderPopup(nd, { expanded: true });
          return true;
        }
        var curBrain = FG.api && FG.api.getActiveBrain ? FG.api.getActiveBrain() : "core";
        var needSwitchBrain = opts.brainId && opts.brainId !== curBrain && state.switchBrain;
        var step = needSwitchBrain ? state.switchBrain(opts.brainId) : Promise.resolve();
        step.then(function () {
          if (opts.targetLayerId && FG.api && FG.api.getActiveLayers && FG.api.getActiveLayers().indexOf(opts.targetLayerId) === -1) {
            var nextLayers = FG.api.getActiveLayers().concat([opts.targetLayerId]);
            var ensureProj = state.refreshProjectsList ? state.refreshProjectsList({ skipReload: true }) : Promise.resolve();
            return ensureProj.then(function () {
              if (state.applyActiveLayers) return state.applyActiveLayers(nextLayers);
              FG.api.setActiveLayers(nextLayers);
              return loadBrain(state.filters.priv, { preserveCamera: true });
            });
          }
        }).then(function () {
          var nd = findNodeForEvent(opts);
          if (focusNode(nd)) return;
          return loadBrain(state.filters.priv, { preserveCamera: true }).then(function () {
            focusNode(findNodeForEvent(opts));
          });
        });
      };
      actRow.appendChild(bFly);
      body.appendChild(actRow);
    }
    card.appendChild(body);

    var hideTimer = null;
    function removeCardNow() {
      if (hideTimer) { clearTimeout(hideTimer); hideTimer = null; }
      card.classList.add("is-fading");
      setTimeout(function () { if (card.parentNode) card.parentNode.removeChild(card); }, 250);
    }
    function armTimer() {
      if (hideTimer) clearTimeout(hideTimer);
      hideTimer = setTimeout(function () {
        hideTimer = null;
        if (card.matches(":hover")) {
          card.addEventListener("mouseleave", function onLeave() {
            setTimeout(function () {
              if (!card.matches(":hover")) removeCardNow();
            }, 2000);
          }, { once: true });
        } else {
          removeCardNow();
        }
      }, 30000);
    }

    closeBtn.onclick = function (e) {
      e.stopPropagation();
      removeCardNow();
    };
    card.onclick = function () {
      card.classList.toggle("is-expanded");
      armTimer();
    };

    stack.appendChild(card);
    armTimer();
    return card;
  }
  FG.showNotification = showEventNotification;

  function removeCuriosityCard(key) {
    var entry = state.curiosityCards[key];
    if (!entry) return;
    if (entry.logTimer) { clearTimeout(entry.logTimer); entry.logTimer = null; }
    delete state.curiosityCards[key];
    if (entry.el) {
      entry.el.classList.add("is-fading");
      setTimeout(function () {
        if (entry.el && entry.el.parentNode) entry.el.parentNode.removeChild(entry.el);
      }, 220);
    }
  }

  function upsertCuriosityCard(opts) {
    var layer = $("curiosityFloatLayer");
    if (!layer || !opts) return null;
    var key = String(opts.key || (opts.pokeId != null ? ("poke-" + opts.pokeId) : ("cur-" + Date.now())));
    if (state.dismissedCuriosityKeys[key]) return null;

    var existing = state.curiosityCards[key];
    if (existing) {
      if (opts.title != null) existing.titleEl.textContent = opts.title;
      if (opts.status != null && existing.statusEl) existing.statusEl.textContent = opts.status;
      if (opts.detail != null && existing.detailTextEl) existing.detailTextEl.textContent = opts.detail;
      return existing.el;
    }

    var card = document.createElement("div");
    card.className = "cur-float-card glass";
    card.setAttribute("data-cur-key", key);
    var idx = Object.keys(state.curiosityCards).length;
    var baseLeft = state.legendPinned ? 344 : 64;
    var initLeft = Math.min(Math.max(16, baseLeft + (idx % 2) * 20), Math.max(16, window.innerWidth - 324));
    var initTop = Math.min(Math.max(76, 82 + (idx % 4) * 116), Math.max(76, window.innerHeight - 210));
    card.style.left = initLeft + "px";
    card.style.top = initTop + "px";

    var head = document.createElement("div");
    head.className = "cur-float-head";
    var badge = document.createElement("span");
    badge.className = "cur-float-badge";
    badge.innerHTML = '<span class="cur-float-dot"></span><span>CURIOSITY WORKING</span>';

    var headActs = document.createElement("div");
    headActs.className = "cur-float-head-acts";
    var btnPopout = null;
    if (opts.pokeId != null) {
      btnPopout = document.createElement("button");
      btnPopout.type = "button";
      btnPopout.className = "ev-toast-close";
      btnPopout.textContent = "↗";
      btnPopout.setAttribute("data-tip", "Pop Out Terminal|Opens this worker's live terminal stream in a larger standalone window.");
      headActs.appendChild(btnPopout);
    }
    var btnToggle = document.createElement("button");
    btnToggle.type = "button";
    btnToggle.className = "ev-toast-close";
    btnToggle.setAttribute("data-tip", "Expand / Collapse Card|Shows or hides the inline live terminal log and task actions.");
    btnToggle.textContent = "⤢";
    var btnCancel = document.createElement("button");
    btnCancel.type = "button";
    btnCancel.className = "ev-toast-close";
    btnCancel.setAttribute("data-tip", "Cancel / Dismiss Task|Marks this curiosity task done and removes the card.");
    btnCancel.textContent = "✕";
    headActs.appendChild(btnToggle);
    headActs.appendChild(btnCancel);
    head.appendChild(badge);
    head.appendChild(headActs);
    card.appendChild(head);

    var titleEl = document.createElement("div");
    titleEl.className = "cur-float-title";
    titleEl.textContent = opts.title || "Exploring Curiosity Gap…";
    card.appendChild(titleEl);

    var statusEl = document.createElement("div");
    statusEl.className = "cur-float-meta";
    statusEl.textContent = opts.status || "Recalling context & verifying…";
    card.appendChild(statusEl);

    var hintEl = document.createElement("div");
    hintEl.className = "cur-float-hint";
    hintEl.textContent = "Drag header to move · Click to expand";
    card.appendChild(hintEl);

    var detailWrap = document.createElement("div");
    detailWrap.className = "cur-float-detail";
    var detailTextEl = document.createElement("div");
    detailTextEl.textContent = opts.detail || opts.title || "Scanning linked memories and researching gap.";
    detailWrap.appendChild(detailTextEl);

    var logPre = document.createElement("pre");
    logPre.className = "cur-float-log" + (opts.pokeId != null ? "" : " hidden");
    logPre.textContent = "Streaming live progress…";
    detailWrap.appendChild(logPre);

    var acts = document.createElement("div");
    acts.className = "cur-float-acts";
    var btnBiggerTerm = null;
    var btnPopWin = null;
    if (opts.pokeId != null) {
      btnBiggerTerm = document.createElement("button");
      btnBiggerTerm.type = "button";
      btnBiggerTerm.className = "btn btn-sm btn-accent";
      btnBiggerTerm.textContent = "⤢ Bigger Terminal";
      btnBiggerTerm.setAttribute("data-tip", "Open Large Terminal Modal|Opens a full-size terminal viewer right inside the HUD.");
      acts.appendChild(btnBiggerTerm);

      btnPopWin = document.createElement("button");
      btnPopWin.type = "button";
      btnPopWin.className = "btn btn-sm";
      btnPopWin.textContent = "↗ Pop Out";
      btnPopWin.setAttribute("data-tip", "Pop Out Browser Window|Opens a dedicated resizable terminal window you can move anywhere.");
      acts.appendChild(btnPopWin);
    }
    var btnCancelFull = document.createElement("button");
    btnCancelFull.type = "button";
    btnCancelFull.className = "btn btn-sm";
    btnCancelFull.textContent = opts.pokeId != null ? "Cancel Task" : "Dismiss";
    btnCancelFull.setAttribute("data-tip", "Cancel / Dismiss|Stops tracking this curiosity card and marks the poke done.");
    acts.appendChild(btnCancelFull);
    detailWrap.appendChild(acts);
    card.appendChild(detailWrap);

    var entry = {
      key: key,
      pokeId: opts.pokeId != null ? opts.pokeId : null,
      el: card,
      titleEl: titleEl,
      statusEl: statusEl,
      detailTextEl: detailTextEl,
      logPre: logPre,
      logTimer: null,
    };
    state.curiosityCards[key] = entry;

    function pollLogIfExpanded() {
      if (entry.pokeId == null || !card.classList.contains("is-expanded") || !state.curiosityCards[key]) return;
      var base = state.data && state.data.baseUrl;
      if (!base || !FG.api.getPokeLog) return;
      FG.api.getPokeLog(base, entry.pokeId).then(function (lr) {
        if (!state.curiosityCards[key] || !card.classList.contains("is-expanded")) return;
        var logTxt = (lr && (lr.log || lr.output)) || "";
        if (logTxt) {
          logPre.classList.remove("hidden");
          logPre.textContent = logTxt.slice(-2600);
          logPre.scrollTop = logPre.scrollHeight;
        }
        if (!lr || lr.running !== false) {
          entry.logTimer = setTimeout(pollLogIfExpanded, 2500);
        }
      });
    }

    function openCardTerminal(popWindow) {
      if (entry.pokeId == null) return;
      var logOpts = {
        type: "poke",
        id: entry.pokeId,
        title: "Curiosity Worker #" + entry.pokeId + " · " + (titleEl.textContent || ""),
      };
      if (popWindow && typeof state.openLogPopout === "function") {
        state.openLogPopout(logOpts);
      } else if (typeof state.openLogModal === "function") {
        state.openLogModal(logOpts);
      }
    }
    if (btnPopout) btnPopout.onclick = function (e) { e.stopPropagation(); openCardTerminal(true); };
    if (btnBiggerTerm) btnBiggerTerm.onclick = function (e) { e.stopPropagation(); openCardTerminal(false); };
    if (btnPopWin) btnPopWin.onclick = function (e) { e.stopPropagation(); openCardTerminal(true); };

    function setExpanded(exp) {
      card.classList.toggle("is-expanded", !!exp);
      btnToggle.textContent = exp ? "–" : "⤢";
      if (exp && entry.pokeId != null) {
        pollLogIfExpanded();
      } else if (entry.logTimer) {
        clearTimeout(entry.logTimer);
        entry.logTimer = null;
      }
    }

    function handleCancel(e) {
      if (e) e.stopPropagation();
      state.dismissedCuriosityKeys[key] = true;
      var base = state.data && state.data.baseUrl;
      if (entry.pokeId != null && base && FG.api.resolvePoke) {
        FG.api.resolvePoke(base, entry.pokeId, "done");
      }
      if (typeof opts.onCancel === "function") opts.onCancel();
      removeCuriosityCard(key);
    }

    btnCancel.onclick = handleCancel;
    btnCancelFull.onclick = handleCancel;
    btnToggle.onclick = function (e) {
      e.stopPropagation();
      setExpanded(!card.classList.contains("is-expanded"));
    };

    var draggedMoved = false;
    head.addEventListener("pointerdown", function (e) {
      if (e.target && e.target.closest && e.target.closest("button")) return;
      e.preventDefault();
      draggedMoved = false;
      var rect = card.getBoundingClientRect();
      var startX = e.clientX;
      var startY = e.clientY;
      var offX = startX - rect.left;
      var offY = startY - rect.top;
      card.classList.add("is-dragging");
      function onMove(mv) {
        if (Math.abs(mv.clientX - startX) > 4 || Math.abs(mv.clientY - startY) > 4) {
          draggedMoved = true;
        }
        var maxX = Math.max(12, window.innerWidth - rect.width - 12);
        var maxY = Math.max(64, window.innerHeight - rect.height - 78);
        var nx = Math.min(Math.max(12, mv.clientX - offX), maxX);
        var ny = Math.min(Math.max(64, mv.clientY - offY), maxY);
        card.style.left = nx + "px";
        card.style.top = ny + "px";
      }
      function onUp() {
        card.classList.remove("is-dragging");
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
      }
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
    });

    card.addEventListener("click", function (e) {
      if (draggedMoved) { draggedMoved = false; return; }
      if (e.target && e.target.closest && e.target.closest("button, pre")) return;
      setExpanded(!card.classList.contains("is-expanded"));
    });

    layer.appendChild(card);
    if (opts.expanded) setExpanded(true);
    return card;
  }

  FG.upsertCuriosityCard = upsertCuriosityCard;
  FG.removeCuriosityCard = removeCuriosityCard;

  function pollActiveCuriosityCards() {
    var base = state.data && state.data.baseUrl;
    if (!base || !FG.api.attentionStatus) return;
    FG.api.attentionStatus(base).then(function (att) {
      var activeList = (att && Array.isArray(att.active_pokes)) ? att.active_pokes : [];
      var activeById = {};
      activeList.forEach(function (ap) {
        if (!ap || ap.id == null) return;
        activeById[ap.id] = true;
        upsertCuriosityCard({
          key: "poke-" + ap.id,
          pokeId: ap.id,
          title: ap.title || ("Task #" + ap.id),
          status: "Working on task #" + ap.id + "…",
          detail: (ap.title || ("Attention/Curiosity Task #" + ap.id)),
        });
      });
      Object.keys(state.curiosityCards).forEach(function (k) {
        var c = state.curiosityCards[k];
        if (c && c.pokeId != null && !activeById[c.pokeId]) {
          removeCuriosityCard(k);
        }
      });
    });
  }

  function runDemoTrace(q) {
    var items = (state.data && state.data.items) || [];
    var lq = q.toLowerCase();
    var matched = items.filter(function (x) {
      return x.title.toLowerCase().includes(lq) || x.text.toLowerCase().includes(lq);
    }).slice(0, 8).map(function (x) { return x.id; });
    if (!matched.length && items.length) matched = items.slice(0, 4).map(function (x) { return x.id; });
    var edges = [];
    if (state.data && state.data.edges) {
      var set = new Set(matched);
      edges = state.data.edges.filter(function (e) { return set.has(e.src) && set.has(e.dst); }).map(function (e) { return [e.src, e.dst]; });
    }
    var ridDemo = "demo_" + Date.now();
    handleTelemetryEvent({ type: "recall_start", recall_id: ridDemo, query: q, intent: "general (demo)", source: "demo" });
    handleTelemetryEvent({ type: "intern_hit", recall_id: ridDemo, intern: "archivist", color: "#fb923c", node_ids: matched.slice(0, 3) });
    handleTelemetryEvent({ type: "intern_hit", recall_id: ridDemo, intern: "associator", color: "#a855f7", node_ids: matched.slice(1, 4) });
    handleTelemetryEvent({ type: "intern_hit", recall_id: ridDemo, intern: "connector", color: "#34d399", node_ids: matched.slice(0, 2) });
    if (edges.length) handleTelemetryEvent({ type: "spreading_edge", recall_id: ridDemo, edges: edges.slice(0, 6) });
    handleTelemetryEvent({ type: "rerank_done", recall_id: ridDemo, selected_ids: matched.slice(0, 3), scores: {} });
    handleTelemetryEvent({
      type: "brief_ready",
      recall_id: ridDemo,
      total_ms: 1.4,
      item_count: matched.length,
      query: q,
      brief_text: buildFallbackBriefText(matched.slice(0, 4)),
    });
  }

  function resolveBrainDisplayLabel(brainId, explicitName) {
    if (explicitName) return explicitName;
    var bid = brainId || (FG.api && FG.api.getActiveBrain ? FG.api.getActiveBrain() : "core");
    var found = (state.brains || []).find(function (b) { return b.id === bid; });
    return (found && (found.display_name || found.name)) || bid || "Core";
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
            brief_text: null,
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
      var briefPayload = null;
      if (ev.recall_id && state.liveTraceBuf[ev.recall_id]) {
        var buf = state.liveTraceBuf[ev.recall_id];
        buf.total_ms = ev.total_ms || 0;
        buf.item_count = ev.item_count || buf.selected_ids.length;
        if (ev.query && !buf.query) buf.query = ev.query;
        if (ev.brief_text) buf.brief_text = ev.brief_text;
        briefPayload = Object.assign({}, buf);
        upsertTraceRecord(buf);
        state.activeTraceId = buf.recall_id;
        delete state.liveTraceBuf[ev.recall_id];
        renderRetraceList();
        if (state.data && state.data.baseUrl) loadTraces();
      } else if (ev.brief_text || ev.query) {
        briefPayload = {
          recall_id: ev.recall_id,
          query: ev.query || "",
          total_ms: ev.total_ms || 0,
          item_count: ev.item_count || 0,
          brief_text: ev.brief_text || "",
          selected_ids: [],
        };
      }
      if (briefPayload && (briefPayload.brief_text || briefPayload.query || (briefPayload.selected_ids && briefPayload.selected_ids.length))) {
        showTopRecallBrief(briefPayload);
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
      showEventNotification({
        badge: "🔔 Attention Alert",
        tone: "graduated",
        title: ev.title || "Attention Poke",
        summary: ev.kind ? ("Type: " + ev.kind) : "Action or follow-up surfaced",
        detail: ev.title || "Open Panel → Review → Attention Pokes for details.",
      });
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
      upsertCuriosityCard({
        key: "spark-" + (ev.source_item_id != null ? ev.source_item_id : "live"),
        title: ev.title || "Investigating Curiosity Gap",
        status: "Gathering context & testing hypotheses…",
        detail: ev.title || "Curiosity cycle running.",
      });
      pollActiveCuriosityCards();
    } else if (ev.type === "discovery_ready") {
      setFiringStatus("Discovery Ready: " + (ev.title || "").slice(0, 48), "curiosity");
      scheduleIdleStatusReset(5000);
      Object.keys(state.curiosityCards).forEach(function (k) {
        if (k.indexOf("spark-") === 0) removeCuriosityCard(k);
      });
      pollActiveCuriosityCards();
      showEventNotification({
        badge: "✦ Discovery Ready",
        tone: "discovery",
        title: ev.title || "Proactive Curiosity Finding",
        summary: "Synthesized into Neocortex",
        detail: (ev.title || "New curiosity discovery saved.") + (ev.item_id != null ? (" (Memory #" + ev.item_id + ")") : ""),
        itemId: ev.item_id,
      });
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
      if (ev.type === "lesson_progress") {
        var stLabel = String(ev.stage || "updated").toLowerCase();
        var isGrad = stLabel === "graduated";
        showEventNotification({
          badge: isGrad ? "★ Playbook Graduated" : ("↑ Lesson " + stLabel),
          tone: isGrad ? "graduated" : "memory",
          title: isGrad ? "Promoted to Basal Ganglia" : ("Stage -> " + stLabel),
          summary: (ev.success_count != null ? (ev.success_count + " verified win(s)") : "Mastery Gate updated"),
          detail: (isGrad ? "This lesson cleared the Mastery Gate and is now an active Basal Ganglia playbook." : "Lesson mastery stage progressed.") + (ev.item_id != null ? (" Memory #" + ev.item_id + ".") : ""),
          itemId: ev.item_id,
        });
      } else if (ev.type === "memory_quarantined") {
        showEventNotification({
          badge: "⚠ Memory Quarantined",
          tone: "warn",
          title: ev.reason || "Moved to Amygdala",
          summary: "Suppressed in recall due to failures or conflict",
          detail: (ev.reason || "Memory quarantined after repeated failures.") + (ev.item_id != null ? (" Memory #" + ev.item_id + ".") : ""),
          itemId: ev.item_id,
        });
      } else if (ev.type === "memory_created") {
        var bLabel = resolveBrainDisplayLabel(ev.brain_id, ev.brain_name);
        var curBrainId = FG.api && FG.api.getActiveBrain ? FG.api.getActiveBrain() : "core";
        var evBrainId = ev.brain_id || curBrainId;
        var sameBrain = evBrainId === curBrainId;
        var targetLayerId = ev.store_target === "project"
          ? (ev.project_uid || null)
          : (ev.store_target === "permanent" ? "permanent" : null);
        var layerLabel = ev.store_target === "project"
          ? (ev.project_name || "Project")
          : (ev.store_target === "permanent" ? "Permanent" : (ev.brain_region || "memory"));
        var curLayers = FG.api && FG.api.getActiveLayers ? FG.api.getActiveLayers() : [];
        var hasPinned = !!(FG.api && FG.api.hasUserPinnedLayers && FG.api.hasUserPinnedLayers());
        var layerHidden = !!(sameBrain && targetLayerId && curLayers.indexOf(targetLayerId) === -1);
        var willAutoEnableLayer = !!(layerHidden && !hasPinned);
        var summaryTxt = "Brain: " + bLabel + " · Layer: " + layerLabel + " · Region: " + (ev.brain_region || "memory");
        var detailTxt = "Stored in brain '" + bLabel + "' (" + layerLabel + " · " + (ev.brain_region || "memory") + "): " + (ev.title || "New memory") + ".";
        var actionLabel = "Inspect in 3D";
        if (!sameBrain) {
          summaryTxt += " (viewing '" + resolveBrainDisplayLabel(curBrainId, null) + "')";
          detailTxt += " Currently viewing another brain — click below to switch and inspect.";
          actionLabel = "Switch Brain & Inspect";
        } else if (layerHidden && !willAutoEnableLayer) {
          summaryTxt += " (layer hidden)";
          detailTxt += " This layer is currently toggled off in your view — click below to show it.";
          actionLabel = "Show Layer & Inspect";
        }
        showEventNotification({
          badge: "⚡ New Memory → " + bLabel,
          tone: "memory",
          title: ev.title || "Memory Stored",
          summary: summaryTxt,
          detail: detailTxt,
          itemId: (ev.item_id != null && ev.item_id > 0) ? ev.item_id : null,
          itemUid: ev.item_uid || null,
          brainId: evBrainId,
          targetLayerId: targetLayerId,
          actionLabel: actionLabel,
        });
      } else if (ev.type === "consolidation_migrate") {
        showEventNotification({
          badge: "☾ Consolidated",
          tone: "sleep",
          title: "Consolidated " + (ev.merged_count || 1) + " memories -> " + (ev.tier || "warm"),
          summary: "Sleep Cycle",
          detail: "Consolidated into a higher-signal canonical memory during Sleep.",
          itemId: ev.target_id,
        });
      }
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

      var prepPromise = Promise.resolve();
      if (lastEv && lastEv.type === "memory_created") {
        if (state.refreshBrainsList) state.refreshBrainsList();
        var curBrainId = FG.api && FG.api.getActiveBrain ? FG.api.getActiveBrain() : "core";
        var evBrainId = lastEv.brain_id || curBrainId;
        if (evBrainId === curBrainId) {
          prepPromise = (state.refreshProjectsList
            ? state.refreshProjectsList({ skipReload: true })
            : Promise.resolve()
          ).then(function () {
            var targetLayerId = lastEv.store_target === "project"
              ? (lastEv.project_uid || null)
              : (lastEv.store_target === "permanent" ? "permanent" : null);
            var hasPinned = !!(FG.api && FG.api.hasUserPinnedLayers && FG.api.hasUserPinnedLayers());
            if (targetLayerId && !hasPinned && FG.api && FG.api.getActiveLayers) {
              var curL = FG.api.getActiveLayers();
              if (curL.indexOf(targetLayerId) === -1) {
                FG.api.setActiveLayers(curL.concat([targetLayerId]), { transient: true });
                if (state.updateBrainLayersLabel) state.updateBrainLayersLabel();
              }
            }
          });
        }
      }

      prepPromise.then(function () {
        return loadBrain(state.filters.priv, { preserveCamera: true });
      }).then(function () {
        if (lastEv && state.brain) {
          var nd = findNodeForEvent({
            itemId: lastEv.item_id,
            itemUid: lastEv.item_uid,
          });
          var targetId = (nd && nd.item) ? nd.item.id : (lastEv.type !== "memory_created" ? lastEv.item_id : null);
          if (targetId != null) {
            if (lastEv.type === "memory_quarantined" && state.brain.lockInNode) {
              state.brain.lockInNode(targetId, false);
            } else if (state.brain.fireNodes) {
              state.brain.fireNodes([targetId], "#38bdf8");
              if (state.brain.lockInNode) state.brain.lockInNode(targetId, true);
            }
          }
          if (lastEv.type === "memory_created" && lastEv.title) {
            var bLbl = resolveBrainDisplayLabel(lastEv.brain_id, lastEv.brain_name);
            setFiringStatus("New Memory → " + bLbl + ": " + String(lastEv.title).slice(0, 36), "active");
            scheduleIdleStatusReset(5000);
          }
        }
      });
    }, 250);
  }

  function startLiveSyncPoll() {
    if (state.liveSyncTimer) clearInterval(state.liveSyncTimer);
    if (state.curiosityPollTimer) clearInterval(state.curiosityPollTimer);
    state.curiosityPollTimer = setInterval(function () {
      if (document.visibilityState === "hidden") return;
      pollActiveCuriosityCards();
    }, 4000);
    pollActiveCuriosityCards();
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
      if (state.updateTopInfoBar) state.updateTopInfoBar();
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
      var legendEl = el && el.closest ? el.closest("#colorLegendWrap") : null;
      var dockEl = el && el.closest ? el.closest("#quickDock, #dockPopover") : null;
      var memEl = el && el.closest ? el.closest("#memPopup") : null;
      var floatEl = el && el.closest ? el.closest("#curiosityFloatLayer") : null;
      var logModalEl = el && el.closest ? el.closest("#logViewerModal") : null;
      var rightPanel = el && el.closest ? el.closest("#controlPanel, #settingsMenu, #opsDrawer") : null;
      var lx, ly;
      if (legendEl) {
        var lr = legendEl.getBoundingClientRect();
        lx = lr.right + 12;
        if (lx + w > window.innerWidth - pad) lx = Math.max(pad, x - w - 16);
        ly = y - h * 0.5;
      } else if (dockEl) {
        var dr = dockEl.getBoundingClientRect();
        var er = el.getBoundingClientRect();
        lx = er.left + er.width * 0.5 - w * 0.5;
        ly = Math.min(dr.top, er.top) - h - 10;
        if (ly < pad) ly = er.bottom + 12;
      } else if (memEl) {
        var mr = memEl.getBoundingClientRect();
        lx = mr.right + 12;
        if (lx + w > window.innerWidth - pad) lx = Math.max(pad, x - w - 16);
        ly = y - h * 0.35;
      } else if (floatEl || logModalEl) {
        var fr = el.getBoundingClientRect();
        lx = fr.left;
        ly = fr.bottom + 10;
        if (ly + h > window.innerHeight - pad) ly = Math.max(pad, fr.top - h - 10);
      } else if (rightPanel) {
        var rect = rightPanel.getBoundingClientRect();
        var leftSlot = Math.min(x - w - 18, rect.left - w - 12);
        lx = leftSlot >= pad ? leftSlot : (x + 14);
        ly = y + 16;
      } else {
        lx = x + 16;
        if (lx + w > window.innerWidth - pad) lx = x - w - 16;
        ly = y + 16;
      }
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
      if (state.activeDockTab && el.closest && el.closest("#quickDock")) return;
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
      if (!el && e.target && e.target.closest) {
        var titled = e.target.closest("[title]");
        if (titled && !titled.closest(".legend-rail-tab")) {
          var t = titled.getAttribute("title");
          if (t && t.trim()) {
            titled.setAttribute("data-tip", t.trim());
            titled.removeAttribute("title");
            el = titled;
          }
        }
      }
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
        if ($("searchResults")) $("searchResults").classList.add("hidden");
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
    $("popClose").onclick = function (e) {
      if (e) e.stopPropagation();
      renderPopup(null);
    };
    if ($("popToggleExpand")) {
      $("popToggleExpand").onclick = function (e) {
        if (e) e.stopPropagation();
        var pop = $("memPopup");
        if (!pop) return;
        setMemPopupExpanded(pop.classList.contains("is-compact"));
      };
    }
    if ($("memPopup")) {
      $("memPopup").addEventListener("click", function (e) {
        var pop = $("memPopup");
        if (!pop || !pop.classList.contains("is-compact")) return;
        if (e.target && e.target.closest && e.target.closest("button")) return;
        setMemPopupExpanded(true);
      });
    }
    function setSettingsTab(tab) {
      state.settingsTab = tab || "dream";
      var map = { viewer: "privacy", privacy: "privacy", dream: "dream", sleep: "sleep", recall: "recall", curiosity: "curiosity", harnesses: "harnesses", alerts: "alerts", system: "system" };
      var subKey = map[state.settingsTab] || "dream";
      state.panelSubtabs.settings = subKey;
      if (state.setPanelSubtab) state.setPanelSubtab("settings", subKey);
      else if (subKey === "harnesses" && renderHarnessesPanel) renderHarnessesPanel();
    }
    if ($("btnCloseSettings")) $("btnCloseSettings").onclick = function () { if (state.closeControlPanel) state.closeControlPanel(); };
    $("btnGear").onclick = function () {
      if (state.openControlPanel) state.openControlPanel("settings", "dream");
    };
    function setHelpTab() {
      // Quick Reference cards render inside the Help Guide sub-tab.
    }
    function openHelpModal() {
      if (typeof setUiMode === "function") setUiMode(true);
      if (state.openControlPanel) state.openControlPanel("brains", "help");
    }
    if ($("btnHelpModal")) $("btnHelpModal").onclick = function () { openHelpModal(); };
    if ($("btnSettingsHelp")) $("btnSettingsHelp").onclick = function () { openHelpModal(); };
    if ($("btnCloseHelp")) $("btnCloseHelp").onclick = function () { if ($("helpModal")) $("helpModal").classList.add("hidden"); };
    $("btnLayout").onclick = function () {
      var next = brain.getLayoutMode() === "brain" ? "semantic" : "brain";
      brain.setLayoutMode(next);
      $("btnLayout").textContent = next === "brain" ? "Brain Atlas" : "Semantic 3D";
    };

    $("fRegion").onchange = function (e) {
      var val = e.target.value;
      state.filters.region = val;
      if (state.filters.enabledRegions) {
        Object.keys(state.filters.enabledRegions).forEach(function (k) {
          state.filters.enabledRegions[k] = (val === "all" || val === k);
        });
      }
      brain.focusRegion(val === "all" ? null : val);
      applyFilters();
    };
    $("fType").onchange = function (e) { state.filters.type = e.target.value; applyFilters(); };
    $("fPrivate").onchange = function (e) { state.filters.priv = e.target.checked; loadBrain(state.filters.priv); };

    if ($("searchBox")) {
      $("searchBox").addEventListener("keydown", function (e) {
        var q = e.target.value.trim();
        if (e.key === "Enter" && q) {
          if (state.data && state.data.baseUrl) {
            FG.api.recall(state.data.baseUrl, q).then(function (r) {
              if (r && r.brief_text) showTopRecallBrief({ query: q, total_ms: r.timing_ms && r.timing_ms.total_ms, item_count: (r.memories || []).length + (r.playbooks_and_rules || []).length, brief_text: r.brief_text });
            });
          } else {
            runDemoTrace(q);
          }
          if ($("searchResults")) $("searchResults").classList.add("hidden");
        }
      });

      $("searchBox").oninput = function (e) {
        var q = e.target.value.trim().toLowerCase();
        var box = $("searchResults");
        if (!box) return;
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
    }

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
    if ($("setShowTeam")) {
      $("setShowTeam").onchange = function (e) {
        var on = !!e.target.checked;
        state.settings.showTeam = on;
        state.settings.showBoss = on;
        state.settings.showInterns = on;
        saveSettingsLocal();
        renderColorLegend();
      };
    }
    $("setShowEdges").onchange = function (e) { state.settings.showEdges = e.target.checked; saveSettingsLocal(); };
    $("setShowCortex").onchange = function (e) {
      state.settings.showCortex = e.target.checked;
      saveSettingsLocal();
      renderColorLegend();
    };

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
          showBoss: true, showInterns: true,
          showEdges: true, showCortex: true, defRideSpeed: 0.5, defRideCam: "ride",
          defRideLines: true, defRideLoop: false, defDemoRedact: false,
        };
        saveSettingsLocal();
        renderColorLegend();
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

    function setSleepModelStatus(msg, tone) {
      var color = tone === "ok" ? "#4ade80" : (tone === "err" ? "#fb7185" : "#94a3b8");
      ["sleepModelStatus", "sleepStatus", "qdSleepStatus", "qdSettingsLlmStatus"].forEach(function (id) {
        var el = $(id);
        if (!el) return;
        el.textContent = msg;
        if (id !== "sleepStatus") el.style.color = color;
      });
    }

    if ($("btnSaveSleepModel")) {
      $("btnSaveSleepModel").onclick = function () {
        var base = resolveDreamBase();
        if (!base) {
          setSleepModelStatus("Demo mode — start live server to save.", "err");
          return;
        }
        var patch = buildSleepPatch();
        setSleepModelStatus("Saving sleep model…", "info");
        FG.api.saveSettings(base, patch).then(function (res) {
          if (!res) {
            setSleepModelStatus("Save error — verify API connection.", "err");
            return;
          }
          setSleepModelStatus("Saved: " + (res["sleep.provider"] || "") + " / " + (res["sleep.model"] || ""), "ok");
          syncSettingsUI(base);
        }).catch(function (err) {
          setSleepModelStatus("Save error: " + (err && err.message ? err.message : String(err)), "err");
        });
      };
    }

    if ($("btnClearSleepKey")) {
      $("btnClearSleepKey").onclick = function () {
        if ($("setSleepApiKey")) $("setSleepApiKey").value = "";
        var base = resolveDreamBase();
        if (!base) return;
        FG.api.saveSettings(base, { "sleep.api_key": "" }).then(function () {
          setSleepModelStatus("Cleared saved API key.", "info");
          syncSettingsUI(base);
        });
      };
    }

    if ($("btnFetchSleepModels")) {
      $("btnFetchSleepModels").onclick = function () {
        var base = resolveDreamBase();
        if (!base) {
          setSleepModelStatus("Demo mode — start live server to fetch models.", "err");
          return;
        }
        var btn = $("btnFetchSleepModels");
        btn.disabled = true;
        setSleepModelStatus("Fetching models from provider…", "info");
        FG.api.fetchSleepModels(base, getSleepOverride()).then(function (r) {
          btn.disabled = false;
          if (!r) {
            setSleepModelStatus("Failed to query /v1/sleep/models.", "err");
            return;
          }
          setSleepDatalist(r.models || []);
          if ((r.models || []).length && $("setSleepModel") && !$("setSleepModel").value.trim()) {
            $("setSleepModel").value = r.models[0];
          }
          setSleepModelStatus(
            r.ok
              ? ("Fetched " + (r.models || []).length + " models (" + r.source + ")")
              : ("Using curated presets (" + (r.error || "endpoint unreachable") + ")"),
            r.ok ? "ok" : "err"
          );
        }).catch(function (err) {
          btn.disabled = false;
          setSleepModelStatus("Fetch failed: " + (err && err.message ? err.message : String(err)), "err");
        });
      };
    }

    if ($("btnTestSleepModel")) {
      $("btnTestSleepModel").onclick = function () {
        var base = resolveDreamBase();
        var btn = $("btnTestSleepModel");
        if (!base) {
          setSleepModelStatus("Demo mode — start live server to test.", "err");
          return;
        }
        btn.disabled = true;
        btn.textContent = "Testing…";
        setSleepModelStatus("Testing sleep model connection…", "info");
        FG.api.testSleepModel(base, getSleepOverride()).then(function (r) {
          btn.disabled = false;
          btn.textContent = "Test LLM";
          if (!r) {
            setSleepModelStatus("Connection test failed (empty server response).", "err");
            return;
          }
          if (r.ok) {
            setSleepModelStatus(
              "Connected \u2713 (" + r.provider + "/" + r.model + " in " + Math.round(r.latency_ms || 0) + "ms): " + (r.sample || "OK"),
              "ok"
            );
          } else {
            setSleepModelStatus(
              "Test failed (" + (r.provider || "") + "/" + (r.model || "") + "): " + (r.error || "unreachable"),
              "err"
            );
          }
        }).catch(function (err) {
          btn.disabled = false;
          btn.textContent = "Test LLM";
          setSleepModelStatus("Connection test error: " + (err && err.message ? err.message : String(err)), "err");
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
      var manualCurKey = "manual-cur-" + Date.now();
      var manualCanceled = false;
      upsertCuriosityCard({
        key: manualCurKey,
        title: payload.question ? payload.question : "Scanning Open Curiosity Gaps",
        status: "Running Curiosity Cycle…",
        detail: payload.question ? ("Exploring: " + payload.question) : "Scanning knowledge gaps, recalling context, and synthesizing discoveries.",
        onCancel: function () { manualCanceled = true; },
      });

      FG.api.runCuriosity(state.data.baseUrl, payload).then(function (r) {
        removeCuriosityCard(manualCurKey);
        if (manualCanceled) return;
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

    function updateTopInfoBar() {
      var el = $("topBrainInfo");
      if (!el) return;
      var activeId = FG.api.getActiveBrain();
      var brainObj = (state.brains || []).find(function (b) { return b.id === activeId; });
      var brainLabel = brainObj ? (brainObj.display_name || brainObj.name || brainObj.id) : activeId;
      var cur = FG.api.getActiveLayers();
      var permOn = cur.indexOf("permanent") !== -1;
      var projsOn = (state.projects || []).filter(function (p) { return cur.indexOf(p.uid) !== -1; });
      var layerParts = [];
      if (permOn) layerParts.push("Permanent");
      projsOn.forEach(function (p) { layerParts.push(p.name || p.uid); });
      var layerTxt = layerParts.length ? (" · " + layerParts.join(" + ")) : "";
      var memTxt = state.data && Array.isArray(state.data.items)
        ? (" (" + state.data.items.length + "m / " + ((state.data.edges && state.data.edges.length) || 0) + "e)")
        : "";
      el.textContent = brainLabel + layerTxt + memTxt;
    }
    state.updateTopInfoBar = updateTopInfoBar;

    function isBrainActiveEntry(b) {
      if (!b) return false;
      if (typeof b.active === "boolean") return b.active;
      if (Array.isArray(state.activeBrains) && state.activeBrains.length) {
        return state.activeBrains.indexOf(b.id) !== -1;
      }
      return b.id === "core";
    }

    function updateDreamActiveTargetsUi() {
      var badge = $("dreamActiveTargetsBadge");
      if (!badge) return;
      var activeList = (state.brains || []).filter(function (b) {
        return !b.trainer_slug && isBrainActiveEntry(b);
      });
      var inactiveCount = (state.brains || []).filter(function (b) {
        return !b.trainer_slug && !isBrainActiveEntry(b);
      }).length;
      if (!activeList.length) {
        badge.textContent = "Active Dream Targets: Shared Core (default)";
        return;
      }
      var names = activeList.map(function (b) { return b.display_name || b.name || b.id; });
      badge.textContent = "Active Dream Targets (" + activeList.length + "): " + names.join(", ") +
        (inactiveCount ? (" · " + inactiveCount + " inactive skipped") : "");
    }

    function refreshBrainsList() {
      var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
      if (!base) return Promise.resolve(null);
      return FG.api.listBrains(base).then(function (res) {
        if (!res || !Array.isArray(res.brains)) return null;
        state.brains = res.brains;
        state.activeBrains = Array.isArray(res.active_brains)
          ? res.active_brains
          : res.brains.filter(function (b) { return b.active; }).map(function (b) { return b.id; });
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
        updateTopInfoBar();
        updateDreamActiveTargetsUi();
        if ($("brainsModal") && !$("brainsModal").classList.contains("hidden")) {
          renderBrainsModal();
        }
        if (state.syncDockPopover) state.syncDockPopover();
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
      updateTopInfoBar();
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
        updateTopInfoBar();
        if ($("opsDrawer") && !$("opsDrawer").classList.contains("hidden")) {
          renderOpsDrawer();
        }
        if ($("brainsModal") && !$("brainsModal").classList.contains("hidden")) {
          renderBrainsModal();
        }
        if (state.syncDockPopover) state.syncDockPopover();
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

    function refreshProjectsList(opts) {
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

        var prevLayers = FG.api.getActiveLayers();
        var hadExplicit = FG.api.hasSavedLayers();
        var hasPinned = !!(FG.api.hasUserPinnedLayers && FG.api.hasUserPinnedLayers());
        var shouldReload = false;

        if (!hasPinned) {
          var initLayers = ["permanent"];
          if (state.activeStartupProject && validSet[state.activeStartupProject]) {
            initLayers.push(state.activeStartupProject);
          } else {
            state.projects.forEach(function (p) {
              if (p.exists_on_disk !== false && initLayers.indexOf(p.uid) === -1) {
                initLayers.push(p.uid);
              }
            });
          }
          prevLayers.forEach(function (id) {
            if (validSet[id] && initLayers.indexOf(id) === -1) initLayers.push(id);
          });
          FG.api.setActiveLayers(initLayers, { transient: true });
          if (!(opts && opts.skipReload) && state.data && state.data.source === "live") {
            shouldReload = hadExplicit
              ? initLayers.some(function (id) { return prevLayers.indexOf(id) === -1; })
              : initLayers.some(function (id) { return id !== "permanent" && id !== state.activeStartupProject; });
          }
        } else {
          var cur = prevLayers;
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
        if (shouldReload) {
          return loadBrain(state.filters.priv, { preserveCamera: true }).then(function () { return res; });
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
      return refreshProjectsList({ skipReload: true }).then(function () {
        return loadBrain(state.filters.priv);
      }).then(function () {
        updateTopInfoBar();
        if ($("opsDrawer") && !$("opsDrawer").classList.contains("hidden")) {
          renderOpsDrawer();
        }
        if ($("brainsModal") && !$("brainsModal").classList.contains("hidden")) {
          renderBrainsModal();
        }
        if (state.syncDockPopover) state.syncDockPopover();
      });
    }

    state.refreshBrainsList = refreshBrainsList;
    state.refreshProjectsList = refreshProjectsList;
    state.applyActiveLayers = applyActiveLayers;
    state.switchBrain = switchBrain;
    state.updateBrainLayersLabel = updateBrainLayersLabel;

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

    function toggleBrainActiveAction(b, statusEl) {
      var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
      if (!base || !FG.api.setBrainActive) return;
      var nextActive = !isBrainActiveEntry(b);
      FG.api.setBrainActive(base, b.id, nextActive).then(function (r) {
        if (!r || r.ok === false || r.error) {
          if (statusEl) statusEl.textContent = "Active toggle error: " + ((r && r.error) || "failed");
          return;
        }
        state.activeBrains = Array.isArray(r.active_brains) ? r.active_brains : state.activeBrains;
        if (statusEl) {
          statusEl.textContent = (b.name || b.id) + " is now " + (nextActive ? "ACTIVE (included in Dreaming)" : "INACTIVE (skipped by Dreaming)") + ".";
        }
        refreshBrainsList();
      });
    }

    function runNoiseCleanAction(b, statusEl) {
      var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
      if (!base || !FG.api.scanBrainNoise) return;
      if (statusEl) statusEl.textContent = "Scanning '" + (b.name || b.id) + "' for system/harness noise…";
      FG.api.scanBrainNoise(base, b.id, true).then(function (dry) {
        if (!dry || dry.ok === false || dry.error) {
          if (statusEl) statusEl.textContent = "Scan error: " + ((dry && dry.error) || "failed");
          return;
        }
        if (!dry.count) {
          if (statusEl) statusEl.textContent = "Clean — 0 system/harness contaminants found in '" + (b.name || b.id) + "'.";
          return;
        }
        var sample = (dry.matches || []).slice(0, 5).map(function (m) {
          return "#" + m.id + ": " + String(m.title || "").slice(0, 60) + " (" + m.reason + ")";
        }).join("\n");
        var ok = window.confirm(
          "Found " + dry.count + " system/harness noise item(s) in '" + (b.name || b.id) + "':\n\n" +
          sample + (dry.count > 5 ? ("\n...and " + (dry.count - 5) + " more") : "") +
          "\n\nSoft-delete these contaminated items now?"
        );
        if (!ok) {
          if (statusEl) statusEl.textContent = "Found " + dry.count + " noise item(s) in '" + (b.name || b.id) + "' (kept unchanged).";
          return;
        }
        FG.api.scanBrainNoise(base, b.id, false).then(function (cleaned) {
          if (statusEl) {
            statusEl.textContent = "Cleaned " + ((cleaned && cleaned.count) || 0) + " system noise item(s) from '" + (b.name || b.id) + "'.";
          }
          refreshBrainsList();
          loadBrain(state.filters.priv);
        });
      });
    }

    function confirmDeleteBrainAction(b, deleteFiles, statusEl) {
      var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
      if (!base || !FG.api.deleteBrain) return;
      if (deleteFiles) {
        var sure = window.confirm(
          "PERMANENTLY DELETE brain '" + (b.name || b.id) + "'?\n\nThis removes all SQLite files and memories inside:\n" +
          (b.path || "") + "\n\nThis cannot be undone."
        );
        if (!sure) return;
      }
      FG.api.deleteBrain(base, b.id, !!deleteFiles).then(function (r) {
        if (!r || r.ok === false || r.error) {
          if (statusEl) statusEl.textContent = "Delete error: " + ((r && r.error) || "failed");
          return;
        }
        if (statusEl) {
          statusEl.textContent = deleteFiles
            ? ("Permanently deleted '" + b.id + "' and its folder.")
            : ("Unregistered '" + b.id + "' (database files kept intact on disk).");
        }
        if (FG.api.getActiveBrain() === b.id) {
          switchBrain("core").then(refreshBrainsList);
        } else {
          refreshBrainsList();
        }
      });
    }

    function renderMergeBrainsPane() {
      var srcBox = $("mergeSourceList");
      var tgtSel = $("mergeTargetSelect");
      if (!srcBox || !tgtSel) return;
      var regularBrains = (state.brains || []).filter(function (b) { return !b.trainer_slug; });
      var prevChecked = new Set(Array.from(srcBox.querySelectorAll("input:checked")).map(function (el) { return el.value; }));
      var prevTarget = tgtSel.value;

      srcBox.innerHTML = "";
      tgtSel.innerHTML = "";
      if (!regularBrains.length) {
        srcBox.appendChild(mkEl("div", "set-status", "No brains loaded yet."));
        return;
      }

      regularBrains.forEach(function (b) {
        var lbl = document.createElement("label");
        lbl.className = "merge-row";
        lbl.setAttribute("data-tip", "Include '" + (b.name || b.id) + "' in Merge|Selects this brain as a source to combine into the target brain.");
        var left = document.createElement("span");
        left.className = "merge-row-left";
        var cb = document.createElement("input");
        cb.type = "checkbox";
        cb.value = b.id;
        cb.checked = prevChecked.has(b.id);
        left.appendChild(cb);
        left.appendChild(document.createTextNode(b.name || b.id));
        lbl.appendChild(left);
        var cnt = (b.stats && b.stats.items != null) ? (b.stats.items + " memories") : b.id;
        lbl.appendChild(mkEl("span", "merge-row-meta", cnt));
        srcBox.appendChild(lbl);

        var opt = document.createElement("option");
        opt.value = b.id;
        opt.textContent = (b.name || b.id) + " (" + cnt + ")";
        tgtSel.appendChild(opt);
      });
      if (prevTarget && Array.from(tgtSel.options).some(function (o) { return o.value === prevTarget; })) {
        tgtSel.value = prevTarget;
      }
    }

    function renderBrainsModal() {
      var listEl = $("brainsList");
      var newProfsEl = $("newBrainProfiles");
      var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
      if (!listEl) return;
      listEl.innerHTML = "";
      var activeViewId = FG.api.getActiveBrain();
      var statusEl = $("brainsModalStatus");

      var regularBrains = (state.brains || []).filter(function (b) { return !b.trainer_slug; });
      var trainerBrains = (state.brains || []).filter(function (b) { return !!b.trainer_slug; });
      var activeGroup = regularBrains.filter(isBrainActiveEntry);
      var inactiveGroup = regularBrains.filter(function (b) { return !isBrainActiveEntry(b); });

      function appendBrainCard(b) {
        var isDreamActive = isBrainActiveEntry(b);
        var card = document.createElement("div");
        card.className = "brain-card" + (b.id === activeViewId ? " active" : "");

        var head = document.createElement("div");
        head.className = "brain-card-head";
        var title = document.createElement("div");
        title.className = "brain-card-title";
        title.appendChild(document.createTextNode(b.name || b.id));
        var badge = document.createElement("span");
        badge.className = "brain-badge" + (b.isolated ? " priv" : "");
        badge.textContent = b.isolated ? "Private (0700)" : "Shared Core";
        title.appendChild(badge);
        if (!b.trainer_slug) {
          var actPill = document.createElement("button");
          actPill.type = "button";
          actPill.className = "brain-active-pill" + (isDreamActive ? " is-active" : "");
          actPill.textContent = isDreamActive ? "● Active (Dreaming ON)" : "○ Inactive (Skipped)";
          actPill.setAttribute("data-tip", "Toggle Active Brain Scope|Active brains participate in Dreaming, Collision Audits, and overnight Auto-Sleep; inactive brains are left untouched.|on:Included in Dreaming|off:Skipped by Dreaming");
          actPill.onclick = function () { toggleBrainActiveAction(b, statusEl); };
          title.appendChild(actPill);
        }
        head.appendChild(title);

        var statsText = (b.stats ? (b.stats.items + " memories · " + b.stats.links + " tracts · " + b.stats.due_pokes + " alerts") : "");
        head.appendChild(mkEl("span", "ops-card-meta", statsText));
        card.appendChild(head);

        card.appendChild(mkEl("div", "brain-card-meta", "Path: " + b.path));
        var agentsTxt = (b.agents && b.agents.length) ? b.agents.join(", ") : "none connected";
        card.appendChild(mkEl("div", "brain-card-meta", "Agents: " + agentsTxt));
        if (b.description) card.appendChild(mkEl("div", "brain-card-meta", b.description));

        var acts = document.createElement("div");
        acts.className = "brain-card-actions";

        var bView = document.createElement("button");
        bView.className = "btn btn-sm" + (b.id === activeViewId ? " btn-accent" : "");
        bView.textContent = b.id === activeViewId ? "Viewing" : "View Brain";
        bView.setAttribute("data-tip", "Switch Viewed Brain|Loads this brain into the 3D Living Brain viewer.");
        bView.onclick = function () { switchBrain(b.id); };
        acts.appendChild(bView);

        if (!b.trainer_slug) {
          var bAct = document.createElement("button");
          bAct.className = "btn btn-sm" + (isDreamActive ? " btn-toggle-on" : "");
          bAct.textContent = isDreamActive ? "Deactivate" : "Activate";
          bAct.setAttribute("data-tip", isDreamActive ? "Deactivate Brain|Excludes this brain from Dreaming and overnight Auto-Sleep." : "Activate Brain|Includes this brain in Dreaming, Collision Audits, and overnight Auto-Sleep.");
          bAct.onclick = function () { toggleBrainActiveAction(b, statusEl); };
          acts.appendChild(bAct);
        }

        var bAssign = document.createElement("button");
        bAssign.className = "btn btn-sm";
        bAssign.textContent = "Connect Agents";
        bAssign.setAttribute("data-tip", "Connect Hermes Profiles|Choose which Hermes profiles read from and write to this brain.");
        bAssign.onclick = function () {
          state.editingBrainId = state.editingBrainId === b.id ? null : b.id;
          renderBrainsModal();
        };
        acts.appendChild(bAssign);

        var bTrainBrain = document.createElement("button");
        bTrainBrain.className = "btn btn-sm";
        bTrainBrain.textContent = "Retrain \u2192";
        bTrainBrain.setAttribute("data-tip", "Retrain Directly (In-Place)|Attaches the Trainer directly to this real brain without cloning into a sandbox.");
        bTrainBrain.onclick = function () {
          state.pendingTrainerPullKey = "brain:" + b.id;
          if (typeof setUiMode === "function") setUiMode(true);
          if (state.openControlPanel) state.openControlPanel("trainer");
        };
        acts.appendChild(bTrainBrain);

        var bRenameBrain = document.createElement("button");
        bRenameBrain.className = "btn btn-sm";
        bRenameBrain.textContent = "Rename";
        bRenameBrain.setAttribute("data-tip", "Rename Brain|Updates this brain's display name.");
        bRenameBrain.onclick = function () {
          var rKey = "brain:" + b.id;
          state.renamingModalKey = state.renamingModalKey === rKey ? null : rKey;
          renderBrainsModal();
        };
        acts.appendChild(bRenameBrain);

        if (!b.trainer_slug) {
          var bGuard = document.createElement("button");
          bGuard.className = "btn btn-sm" + (b.block_system_noise ? " btn-toggle-on" : "");
          bGuard.textContent = b.block_system_noise ? "Noise Guard: ON" : "Noise Guard: OFF";
          bGuard.setAttribute("data-tip", "System Noise Guard|Blocks host OS, GPU, and Locira harness errors from contaminating this brain.|on:Rejects system noise writes|off:Allows all writes");
          bGuard.onclick = function () {
            if (!base || !FG.api.setBrainGuard) return;
            FG.api.setBrainGuard(base, b.id, { block_system_noise: !b.block_system_noise }).then(function (r) {
              if (statusEl) {
                statusEl.textContent = (r && r.ok)
                  ? ("Noise Guard " + (!b.block_system_noise ? "enabled" : "disabled") + " on '" + (b.name || b.id) + "'.")
                  : ("Error: " + ((r && r.error) || "failed"));
              }
              refreshBrainsList();
            });
          };
          acts.appendChild(bGuard);

          var bScan = document.createElement("button");
          bScan.className = "btn btn-sm";
          bScan.textContent = "Clean Noise";
          bScan.setAttribute("data-tip", "Scan & Clean System Noise|Scans this brain for leaked host OS, GPU, test-probe, or harness meta items and lets you remove them.");
          bScan.onclick = function () { runNoiseCleanAction(b, statusEl); };
          acts.appendChild(bScan);
        }

        var bEnv = document.createElement("button");
        bEnv.className = "btn btn-sm";
        bEnv.textContent = "Copy Folder Env";
        bEnv.setAttribute("data-tip", "Copy LOCIRA_HOME Variable|Copies LOCIRA_HOME=<path> for scripts or external harnesses.");
        bEnv.onclick = function () {
          var snippet = "LOCIRA_HOME=" + b.path;
          if (navigator.clipboard && navigator.clipboard.writeText) {
            navigator.clipboard.writeText(snippet);
          }
          if (statusEl) statusEl.textContent = "Copied: " + snippet;
        };
        acts.appendChild(bEnv);

        if (b.id !== "core" && !b.trainer_slug) {
          var bUnreg = document.createElement("button");
          bUnreg.className = "btn btn-sm";
          bUnreg.textContent = "Unregister";
          bUnreg.setAttribute("data-tip", "Unregister Brain|Hides this brain from the registry switcher while keeping its database files intact on disk.");
          bUnreg.onclick = function () { confirmDeleteBrainAction(b, false, statusEl); };
          acts.appendChild(bUnreg);

          var bDelPerm = document.createElement("button");
          bDelPerm.className = "btn btn-sm btn-danger";
          bDelPerm.textContent = "Delete";
          bDelPerm.setAttribute("data-tip", "Delete Brain Permanently|Removes this brain from the registry AND permanently deletes its folder and SQLite database on disk.");
          bDelPerm.onclick = function () { confirmDeleteBrainAction(b, true, statusEl); };
          acts.appendChild(bDelPerm);
        }
        card.appendChild(acts);

        if (state.renamingModalKey === "brain:" + b.id) {
          var renRow = document.createElement("div");
          renRow.className = "dock-inline-rename";
          renRow.style.marginTop = "8px";
          var rInp = document.createElement("input");
          rInp.type = "text";
          rInp.value = b.display_name || b.name || b.id;
          rInp.placeholder = "New brain display name…";
          var rSave = document.createElement("button");
          rSave.className = "btn btn-sm btn-accent";
          rSave.textContent = "Save";
          function submitBrainModalRename() {
            var nextName = rInp.value.trim();
            if (!nextName || !base || !FG.api.renameBrain) return;
            rSave.disabled = true;
            FG.api.renameBrain(base, b.id, nextName).then(function (r) {
              rSave.disabled = false;
              if (!r || r.ok === false || r.error) {
                if (statusEl) statusEl.textContent = "Rename error: " + ((r && r.error) || "failed");
                return;
              }
              state.renamingModalKey = null;
              if (statusEl) statusEl.textContent = "Renamed brain to '" + nextName + "'.";
              refreshBrainsList().then(function () {
                updateTopInfoBar();
                renderBrainsModal();
              });
            });
          }
          rSave.onclick = submitBrainModalRename;
          rInp.addEventListener("keydown", function (e) { if (e.key === "Enter") submitBrainModalRename(); });
          var rCancel = document.createElement("button");
          rCancel.className = "btn btn-sm";
          rCancel.textContent = "Cancel";
          rCancel.onclick = function () { state.renamingModalKey = null; renderBrainsModal(); };
          renRow.appendChild(rInp);
          renRow.appendChild(rSave);
          renRow.appendChild(rCancel);
          card.appendChild(renRow);
        }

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
              if (statusEl) statusEl.textContent = "Select at least one Hermes profile to wire.";
              return;
            }
            FG.api.assignBrain(base, b.id, { hermes_profiles: picked, sync_turns: !!syncCb.checked }).then(function (r) {
              if (r && r.error) {
                if (statusEl) statusEl.textContent = "Error: " + r.error;
                return;
              }
              state.editingBrainId = null;
              if (statusEl) statusEl.textContent = "Wired " + picked.join(", ") + " -> " + b.id + " (restart hermes-gateway to apply).";
              refreshBrainsList();
            });
          };
          foot.appendChild(bSave);
          box.appendChild(foot);
          card.appendChild(box);
        }

        listEl.appendChild(card);
      }

      if (activeGroup.length) {
        listEl.appendChild(mkEl("div", "brain-group-hdr", "Active Brains (" + activeGroup.length + ") — Included in Dreaming & Auto-Sleep"));
        activeGroup.forEach(appendBrainCard);
      }
      if (inactiveGroup.length) {
        listEl.appendChild(mkEl("div", "brain-group-hdr", "Inactive Brains (" + inactiveGroup.length + ") — Skipped by Dreaming"));
        inactiveGroup.forEach(appendBrainCard);
      }
      if (trainerBrains.length) {
        listEl.appendChild(mkEl("div", "brain-group-hdr", "Trainer Workspaces (" + trainerBrains.length + ")"));
        trainerBrains.forEach(appendBrainCard);
      }

      renderMergeBrainsPane();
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

            var bTrainProj = document.createElement("button");
            bTrainProj.className = "btn btn-sm";
            bTrainProj.textContent = "Retrain \u2192";
            bTrainProj.disabled = !p.exists_on_disk;
            bTrainProj.setAttribute("data-tip", "Retrain Directly (In-Place)|Attaches the Trainer directly to this real project sub-brain (no sandbox copy) to continue or expand training.");
            bTrainProj.onclick = function () {
              state.pendingTrainerPullKey = "project:" + p.uid;
              if (typeof setUiMode === "function") setUiMode(true);
              if (state.openControlPanel) state.openControlPanel("trainer");
            };
            acts.appendChild(bTrainProj);

            var bRenProj = document.createElement("button");
            bRenProj.className = "btn btn-sm";
            bRenProj.textContent = "Rename";
            bRenProj.setAttribute("data-tip", "Rename Project Sub-Brain|Updates this project's display name.");
            bRenProj.onclick = function () {
              var rKey = "project:" + p.uid;
              state.renamingModalKey = state.renamingModalKey === rKey ? null : rKey;
              renderBrainsModal();
            };
            acts.appendChild(bRenProj);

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

            if (state.renamingModalKey === "project:" + p.uid) {
              var pRenRow = document.createElement("div");
              pRenRow.className = "dock-inline-rename";
              pRenRow.style.marginTop = "8px";
              var prInp = document.createElement("input");
              prInp.type = "text";
              prInp.value = p.name || p.uid;
              prInp.placeholder = "New project name…";
              var prSave = document.createElement("button");
              prSave.className = "btn btn-sm btn-accent";
              prSave.textContent = "Save";
              function submitProjModalRename() {
                var nextName = prInp.value.trim();
                if (!nextName || !base || !FG.api.renameProject) return;
                prSave.disabled = true;
                FG.api.renameProject(base, p.uid, nextName).then(function (r) {
                  prSave.disabled = false;
                  if (!r || r.ok === false || r.error) {
                    if ($("brainsModalStatus")) $("brainsModalStatus").textContent = "Rename error: " + ((r && r.error) || "failed");
                    return;
                  }
                  state.renamingModalKey = null;
                  if ($("brainsModalStatus")) $("brainsModalStatus").textContent = "Renamed project to '" + nextName + "'.";
                  refreshProjectsList().then(function () {
                    updateTopInfoBar();
                    renderBrainsModal();
                  });
                });
              }
              prSave.onclick = submitProjModalRename;
              prInp.addEventListener("keydown", function (e) { if (e.key === "Enter") submitProjModalRename(); });
              var prCancel = document.createElement("button");
              prCancel.className = "btn btn-sm";
              prCancel.textContent = "Cancel";
              prCancel.onclick = function () { state.renamingModalKey = null; renderBrainsModal(); };
              pRenRow.appendChild(prInp);
              pRenRow.appendChild(prSave);
              pRenRow.appendChild(prCancel);
              card.appendChild(pRenRow);
            }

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
          block_system_noise: $("newBrainBlockNoise") ? !!$("newBrainBlockNoise").checked : true,
          active: true,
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

    if ($("btnMergeBrains")) {
      $("btnMergeBrains").onclick = function () {
        var base = (state.data && state.data.baseUrl) || FG.api.resolveBase();
        var stEl = $("mergeStatus");
        if (!base) {
          if (stEl) stEl.textContent = "Live server required to merge brains.";
          return;
        }
        var picked = Array.from(($("mergeSourceList") || document).querySelectorAll("#mergeSourceList input:checked")).map(function (el) { return el.value; });
        var newName = ($("mergeNewName") && $("mergeNewName").value.trim()) || "";
        var newDesc = ($("mergeNewDesc") && $("mergeNewDesc").value.trim()) || "";
        var targetId = ($("mergeTargetSelect") && $("mergeTargetSelect").value) || "core";
        var trustGrad = $("mergeTrustGraduated") ? !!$("mergeTrustGraduated").checked : true;
        var delSources = $("mergeDeleteSources") ? !!$("mergeDeleteSources").checked : false;
        if (!picked.length) {
          if (stEl) stEl.textContent = "Select at least one source brain to merge.";
          return;
        }
        if (delSources) {
          var okDel = window.confirm("Merge and PERMANENTLY DELETE the selected non-core source brain directories after import?");
          if (!okDel) return;
        }
        $("btnMergeBrains").disabled = true;
        if (stEl) stEl.textContent = "Merging " + picked.length + " brain(s)…";
        FG.api.mergeBrains(base, {
          source_brain_ids: picked,
          target_brain_id: newName ? null : targetId,
          create_new_name: newName || null,
          create_new_description: newDesc || null,
          trust_graduated: trustGrad,
          delete_sources: delSources,
        }).then(function (r) {
          $("btnMergeBrains").disabled = false;
          if (!r || r.ok === false || r.error) {
            if (stEl) stEl.textContent = "Merge error: " + ((r && r.error) || "failed");
            return;
          }
          if ($("mergeNewName")) $("mergeNewName").value = "";
          if ($("mergeNewDesc")) $("mergeNewDesc").value = "";
          if (stEl) {
            stEl.textContent = "Merged [" + (r.merged_sources || []).join(", ") + "] -> '" + (r.target_brain_name || r.target_brain_id) +
              "': +" + (r.imported || 0) + " imported, " + (r.skipped || 0) + " already present" +
              ((r.deleted_sources && r.deleted_sources.length) ? (", deleted: " + r.deleted_sources.join(", ")) : "") + ".";
          }
          refreshBrainsList().then(function () {
            if (r.target_brain_id) switchBrain(r.target_brain_id);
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
    state.openLogModal = openLogModal;
    state.openLogPopout = openLogPopout;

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

      var modeBar = document.createElement("div");
      modeBar.style.cssText = "display:flex;gap:6px;margin-bottom:8px;";
      var bModeNew = mkEl("button", "btn btn-sm btn-accent", "✨ New Brain");
      bModeNew.id = "trModeNewBtn";
      var bModeExisting = mkEl("button", "btn btn-sm", "🧠 Existing");
      bModeExisting.id = "trModeExistingBtn";
      modeBar.appendChild(bModeNew);
      modeBar.appendChild(bModeExisting);
      body.appendChild(modeBar);

      var statusCard = mkEl("div", "ops-card");
      var badgeRow = document.createElement("div");
      badgeRow.style.cssText = "display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;margin-bottom:4px;";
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
      badgeRow.appendChild(leftBadge);
      statusCard.appendChild(badgeRow);
      var metaLine = mkEl("div", "ops-card-meta", "Loading stats…");
      metaLine.id = "trStatsMeta";
      statusCard.appendChild(metaLine);

      var btnRow = document.createElement("div");
      btnRow.className = "ops-card-actions";
      btnRow.style.marginTop = "6px";
      var bStart = mkEl("button", "btn btn-sm btn-accent", "▶ Start");
      bStart.id = "btnTrStart";
      bStart.setAttribute("data-tip", "Start Trainer|Launches or resumes the background Brain Trainer for the selected question or topic.");
      var bStop = mkEl("button", "btn btn-sm", "■ Stop");
      bStop.id = "btnTrStop";
      bStop.setAttribute("data-tip", "Stop Trainer|Cleanly stops the active trainer after saving progress; restarting resumes where it left off.");
      var bViewLive = mkEl("button", "btn btn-sm btn-accent", "👁 3D");
      bViewLive.id = "btnTrViewLive";
      bViewLive.setAttribute("data-tip", "View Standalone Brain Live in 3D|Switches the 3D Living Brain directly to this isolated trainer workspace.");
      var bPlug = mkEl("button", "btn btn-sm", "⚡ Add Pack");
      bPlug.id = "btnTrPlug";
      bPlug.setAttribute("data-tip", "Add Trained Pack|Installs the latest standalone .ctxpack into your active Main Brain.");
      var bRefresh = mkEl("button", "btn btn-sm", "↻");
      bRefresh.id = "btnTrRefresh";
      btnRow.appendChild(bStart);
      btnRow.appendChild(bStop);
      btnRow.appendChild(bViewLive);
      btnRow.appendChild(bPlug);
      btnRow.appendChild(bRefresh);
      statusCard.appendChild(btnRow);
      body.appendChild(statusCard);

      var simpleNewPane = mkEl("div", "ops-card");
      simpleNewPane.id = "trSimpleNewPane";
      simpleNewPane.innerHTML =
        "<div style='display:flex;align-items:center;justify-content:space-between;gap:8px;margin-bottom:4px;'>" +
          "<span style='font-weight:600;font-size:12px;'>1. Brain Name <span style='font-weight:400;opacity:0.7;'>(optional)</span></span>" +
          "<span id='trSimpleSlugHint' style='font-size:10.5px;color:#94a3b8;'></span>" +
        "</div>" +
        "<input id='trSimpleName' type='text' placeholder='e.g. Rocket Propulsion (auto-named if blank)' style='width:100%;box-sizing:border-box;background:rgba(255,255,255,0.08);border:1px solid var(--border);color:var(--text);border-radius:8px;padding:6px 8px;font:inherit;font-size:12px;margin-bottom:8px;' />" +
        "<div style='font-weight:600;font-size:12px;margin-bottom:4px;'>2. What should this brain learn?</div>" +
        "<textarea id='trSimpleGoal' rows='2' placeholder='Topic or research question — e.g. How does regenerative cooling work in methalox nozzles?' style='width:100%;box-sizing:border-box;background:rgba(255,255,255,0.08);border:1px solid var(--border);color:var(--text);border-radius:8px;padding:6px 8px;font:inherit;font-size:12px;resize:vertical;margin-bottom:8px;'></textarea>" +
        "<div style='font-weight:600;font-size:12px;margin-bottom:4px;'>3. Style</div>" +
        "<div id='trSimpleStyleBar' style='display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:5px;margin-bottom:8px;'>" +
          "<button type='button' class='btn btn-sm' data-style='exact'>Exact<br><span style='font-size:9.5px;opacity:0.75;'>Math/Code</span></button>" +
          "<button type='button' class='btn btn-sm btn-accent' data-style='balanced'>Balanced<br><span style='font-size:9.5px;opacity:0.75;'>Practical</span></button>" +
          "<button type='button' class='btn btn-sm' data-style='creative'>Creative<br><span style='font-size:9.5px;opacity:0.75;'>Synthesis</span></button>" +
          "<button type='button' class='btn btn-sm' data-style='frontier'>Frontier<br><span style='font-size:9.5px;opacity:0.75;'>Theory</span></button>" +
        "</div>" +
        "<div style='font-weight:600;font-size:12px;margin-bottom:4px;'>4. Starter Seeds <span style='font-weight:400;opacity:0.7;'>(optional, 1 per line)</span></div>" +
        "<textarea id='trSimpleSeeds' rows='2' placeholder='Optional starter questions (one per line) — leave blank to auto-seed' style='width:100%;box-sizing:border-box;background:rgba(255,255,255,0.08);border:1px solid var(--border);color:var(--text);border-radius:8px;padding:6px 8px;font:inherit;font-size:12px;resize:vertical;margin-bottom:8px;'></textarea>" +
        "<div class='ops-card-actions'>" +
          "<button id='btnTrSimpleStart' type='button' class='btn btn-sm btn-accent'>▶ Start Training</button>" +
          "<button id='btnTrSimplePlanOnly' type='button' class='btn btn-sm'>🌱 Seed &amp; Plan Only</button>" +
        "</div>";
      body.appendChild(simpleNewPane);

      var simpleExistingPane = document.createElement("div");
      simpleExistingPane.id = "trSimpleExistingPane";
      simpleExistingPane.className = "hidden";

      var chipsCard = mkEl("div", "ops-card");
      chipsCard.innerHTML =
        "<div class='ops-card-title' style='margin-bottom:6px;'>Trainers &amp; Workspaces</div>" +
        "<div id='trChipsWrap' style='display:flex;gap:5px;flex-wrap:wrap;margin-bottom:8px;'></div>" +
        "<div style='display:flex;gap:6px;align-items:center;'>" +
          "<input id='trQuickSeedInput' type='text' placeholder='Drop a new curiosity seed into selected trainer…' style='flex:1;min-width:0;' />" +
          "<button id='btnTrQuickSeed' type='button' class='btn btn-sm'>🌱 +Seed</button>" +
        "</div>";
      simpleExistingPane.appendChild(chipsCard);

      var pullCard = mkEl("div", "ops-card");
      pullCard.innerHTML =
        "<div class='ops-card-title' style='margin-bottom:4px;'>Retrain Existing Brain In-Place</div>" +
        "<div class='ops-card-meta' style='margin-bottom:6px;'>Attach the Trainer directly to a real profile brain or sub-brain without cloning.</div>" +
        "<div class='set-row'>" +
          "<span>Target Brain</span>" +
          "<select id='trPullBrainSelect'><option value=''>Loading brains &amp; projects…</option></select>" +
        "</div>" +
        "<div class='set-row'>" +
          "<span>Focus Goal (optional)</span>" +
          "<input id='trPullFocusInput' type='text' placeholder='Optional direction or question to add' />" +
        "</div>" +
        "<div class='set-row'>" +
          "<span>Slug (optional)</span>" +
          "<input id='trPullTargetSlug' type='text' placeholder='Defaults to source name' />" +
        "</div>" +
        "<div class='ops-card-actions' style='margin-top:6px;'>" +
          "<button id='btnTrPullBrain' type='button' class='btn btn-sm btn-accent'>Attach Brain In-Place</button>" +
        "</div>" +
        "<div id='trPullStatus' class='set-status' style='margin-top:4px;'></div>";
      simpleExistingPane.appendChild(pullCard);
      body.appendChild(simpleExistingPane);

      var advDetails = document.createElement("details");
      advDetails.id = "trAdvDetails";
      advDetails.style.cssText = "margin-bottom:8px;";
      var advSummary = document.createElement("summary");
      advSummary.textContent = "⚙ Advanced Settings — Model, Sampling, Cadence, Schedule";
      advSummary.style.cssText = "cursor:pointer;font-size:12px;font-weight:600;padding:8px 10px;background:rgba(255,255,255,0.04);border:1px solid var(--border);border-radius:10px;color:#cbd5e1;user-select:none;";
      advDetails.appendChild(advSummary);

      var formCard = mkEl("div", "ops-card");
      formCard.style.marginTop = "6px";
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
      advDetails.appendChild(formCard);
      body.appendChild(advDetails);

      var logDetails = document.createElement("details");
      logDetails.id = "trLogDetails";
      logDetails.style.cssText = "margin-bottom:8px;";
      var logSummary = document.createElement("summary");
      logSummary.textContent = "📜 Live Trainer Log";
      logSummary.style.cssText = "cursor:pointer;font-size:12px;font-weight:600;padding:8px 10px;background:rgba(255,255,255,0.04);border:1px solid var(--border);border-radius:10px;color:#cbd5e1;user-select:none;";
      logDetails.appendChild(logSummary);
      var termWrap = document.createElement("div");
      termWrap.className = "poke-term-wrap";
      termWrap.style.marginTop = "6px";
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
        "<pre id='trLogBox' class='poke-term' style='min-height:170px;max-height:260px;'>Loading trainer log…</pre>";
      logDetails.appendChild(termWrap);
      body.appendChild(logDetails);

      var trainerTabMode = "new";
      function setTrainerTabMode(mode) {
        trainerTabMode = mode === "existing" ? "existing" : "new";
        if ($("trModeNewBtn")) $("trModeNewBtn").classList.toggle("btn-accent", trainerTabMode === "new");
        if ($("trModeExistingBtn")) $("trModeExistingBtn").classList.toggle("btn-accent", trainerTabMode === "existing");
        if ($("trSimpleNewPane")) $("trSimpleNewPane").classList.toggle("hidden", trainerTabMode !== "new");
        if ($("trSimpleExistingPane")) $("trSimpleExistingPane").classList.toggle("hidden", trainerTabMode !== "existing");
      }
      if ($("trModeNewBtn")) $("trModeNewBtn").onclick = function () { setTrainerTabMode("new"); };
      if ($("trModeExistingBtn")) $("trModeExistingBtn").onclick = function () { setTrainerTabMode("existing"); };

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

      function syncSimpleStylePills(prof) {
        var bar = $("trSimpleStyleBar");
        if (!bar) return;
        Array.from(bar.querySelectorAll("[data-style]")).forEach(function (btn) {
          btn.classList.toggle("btn-accent", btn.getAttribute("data-style") === prof);
        });
      }
      function slugifySimpleNameJs(text) {
        return String(text || "").trim().toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 48).replace(/-+$/, "");
      }
      function updateSimpleGoalSlugHint() {
        var nameInp = $("trSimpleName");
        var inp = $("trSimpleGoal");
        var hint = $("trSimpleSlugHint");
        if (!hint) return;
        var name = nameInp ? nameInp.value.trim() : "";
        var slug = name ? slugifySimpleNameJs(name) : slugifyQuestionJs(inp ? inp.value : "");
        hint.textContent = slug ? ("slug: " + slug) : "";
      }
      if ($("trSimpleName")) {
        $("trSimpleName").oninput = function () {
          updateSimpleGoalSlugHint();
        };
      }
      if ($("trSimpleGoal")) {
        $("trSimpleGoal").oninput = function () {
          updateSimpleGoalSlugHint();
        };
      }
      if ($("trSimpleStyleBar")) {
        syncSimpleStylePills(tf.researchProfile && tf.researchProfile !== "auto" ? tf.researchProfile : "balanced");
        Array.from($("trSimpleStyleBar").querySelectorAll("[data-style]")).forEach(function (btn) {
          btn.onclick = function () {
            var style = btn.getAttribute("data-style") || "balanced";
            if ($("trResearchProfile")) {
              $("trResearchProfile").value = style;
              $("trResearchProfile").onchange();
            }
            syncSimpleStylePills(style);
          };
        });
      }
      function launchSimpleNewTrainer(planOnly) {
        var name = ($("trSimpleName") && $("trSimpleName").value || "").trim();
        var goal = ($("trSimpleGoal") && $("trSimpleGoal").value || "").trim();
        if (name.length < 2 && goal.length < 3) {
          if (st) st.textContent = "Enter a brain name or what this brain should learn first.";
          if ($("trSimpleName")) $("trSimpleName").focus();
          return;
        }
        var seeds = ($("trSimpleSeeds") && $("trSimpleSeeds").value || "")
          .split(/\r?\n/)
          .map(function (s) { return s.trim(); })
          .filter(Boolean)
          .slice(0, 12);
        var isQuestion = !name && (goal.indexOf("?") !== -1 || goal.split(/\s+/).length >= 4);
        var prof = (tf.researchProfile && tf.researchProfile !== "auto") ? tf.researchProfile : "balanced";
        var derivedSlug = (name ? slugifySimpleNameJs(name) : slugifyQuestionJs(goal)) || "custom-brain";

        manualTopicPick = true;
        if (isQuestion) {
          tf.topic = "__question__";
          tf.question = goal;
        } else {
          tf.topic = "__custom__";
          tf.customTopic = name || derivedSlug;
          tf.question = goal || name;
        }
        tf.researchProfile = prof;
        syncFormToDom();
        saveTrainerForm();

        if ($("btnTrSimpleStart")) $("btnTrSimpleStart").disabled = true;
        if ($("btnTrSimplePlanOnly")) $("btnTrSimplePlanOnly").disabled = true;
        if (st) st.textContent = (planOnly ? "Seeding & planning '" : "Starting '") + derivedSlug + "'…";

        FG.api.trainerStart(base, {
          topic: isQuestion ? "__question__" : (name || derivedSlug),
          question: goal || name,
          seeds: seeds,
          plan_only: !!planOnly,
          model: tf.model,
          endpoint: tf.endpoint,
          reasoning: tf.reasoning,
          research_profile: prof,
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
          if ($("btnTrSimpleStart")) $("btnTrSimpleStart").disabled = false;
          if ($("btnTrSimplePlanOnly")) $("btnTrSimplePlanOnly").disabled = false;
          if (!r || !r.ok) {
            if (st) st.textContent = "Start failed: " + ((r && r.error) || "unknown error");
            return;
          }
          if (r.slug) {
            tf.topic = r.slug;
            syncFormToDom();
            saveTrainerForm();
          }
          if ($("trLogDetails")) $("trLogDetails").open = true;
          if (st) st.textContent = (r.output || ((planOnly ? "Planned & seeded '" : "Started '") + (r.slug || derivedSlug) + "'.")).split("\n")[0];
          setTrainerTabMode("existing");
          pollTrainerOnce();
        });
      }
      if ($("btnTrSimpleStart")) $("btnTrSimpleStart").onclick = function () { launchSimpleNewTrainer(false); };
      if ($("btnTrSimplePlanOnly")) $("btnTrSimplePlanOnly").onclick = function () { launchSimpleNewTrainer(true); };

      if ($("btnTrQuickSeed")) {
        $("btnTrQuickSeed").onclick = function () {
          var q = ($("trQuickSeedInput") && $("trQuickSeedInput").value || "").trim();
          var slug = activeTrainerTopic();
          if (q.length < 3) {
            if (st) st.textContent = "Enter a seed question first.";
            if ($("trQuickSeedInput")) $("trQuickSeedInput").focus();
            return;
          }
          var btn = $("btnTrQuickSeed");
          btn.disabled = true;
          if (st) st.textContent = "Planting seed into 'trainer:" + slug + "'…";
          fetch(base + "/v1/curiosity/seed?brain=" + encodeURIComponent("trainer:" + slug), {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ question: q, topic_path: slug + "/curiosity", depth: 0 }),
          }).then(function (resp) { return resp.json(); }).then(function (r) {
            btn.disabled = false;
            if (r && r.error) {
              if (st) st.textContent = "Seed failed: " + r.error;
              return;
            }
            if ($("trQuickSeedInput")) $("trQuickSeedInput").value = "";
            if (st) st.textContent = "Seed planted into '" + slug + "' (id #" + (r && r.id != null ? r.id : "?") + ").";
            pollTrainerOnce();
          }).catch(function (err) {
            btn.disabled = false;
            if (st) st.textContent = "Seed error: " + String(err);
          });
        };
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
        if ($("trLogDetails") && running) $("trLogDetails").open = true;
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

      function refreshPullBrainOptions() {
        var sel = $("trPullBrainSelect");
        if (!sel || !base) return;
        Promise.all([
          FG.api.listBrains ? FG.api.listBrains(base) : Promise.resolve(null),
          FG.api.listProjects ? FG.api.listProjects(base) : Promise.resolve(null),
        ]).then(function (pair) {
          var bRes = pair[0];
          var pRes = pair[1];
          var prevVal = state.pendingTrainerPullKey || sel.value || "";
          sel.innerHTML = "";

          var brains = (bRes && Array.isArray(bRes.brains)) ? bRes.brains : [];
          if (brains.length) {
            var ogB = document.createElement("optgroup");
            ogB.label = "Profile Brains";
            brains.forEach(function (b) {
              var opt = document.createElement("option");
              opt.value = "brain:" + b.id;
              var st = b.stats || {};
              opt.textContent = (b.name || b.id) + " (" + (st.items || 0) + " items)";
              ogB.appendChild(opt);
            });
            sel.appendChild(ogB);
          }

          var projects = (pRes && Array.isArray(pRes.projects)) ? pRes.projects.filter(function (p) { return p.exists_on_disk; }) : [];
          if (projects.length) {
            var ogP = document.createElement("optgroup");
            ogP.label = "Project Sub-Brains";
            projects.forEach(function (p) {
              var opt = document.createElement("option");
              opt.value = "project:" + p.uid;
              opt.textContent = (p.name || p.uid) + " [" + (p.brain_id || "core") + "] (" + (p.items || 0) + " items)";
              ogP.appendChild(opt);
            });
            sel.appendChild(ogP);
          }

          if (!sel.options.length) {
            var emptyOpt = document.createElement("option");
            emptyOpt.value = "";
            emptyOpt.textContent = "No brains or project sub-brains found";
            sel.appendChild(emptyOpt);
          } else if (prevVal && Array.from(sel.options).some(function (o) { return o.value === prevVal; })) {
            sel.value = prevVal;
          }
          state.pendingTrainerPullKey = null;
        });
      }

      if ($("btnTrPullBrain")) {
        $("btnTrPullBrain").onclick = function () {
          var sel = $("trPullBrainSelect");
          var stEl = $("trPullStatus");
          var val = sel ? sel.value : "";
          if (!val) {
            if (stEl) stEl.textContent = "Select a source brain or project first.";
            return;
          }
          var payload = {
            target_slug: ($("trPullTargetSlug") && $("trPullTargetSlug").value.trim()) || undefined,
            focus_question: ($("trPullFocusInput") && $("trPullFocusInput").value.trim()) || undefined,
          };
          if (val.indexOf("brain:") === 0) payload.source_brain_id = val.slice(6);
          else if (val.indexOf("project:") === 0) payload.source_project = val.slice(8);

          var btn = $("btnTrPullBrain");
          btn.disabled = true;
          if (stEl) stEl.textContent = "Attaching trainer directly to real brain…";
          FG.api.trainerImportBrain(base, payload).then(function (r) {
            btn.disabled = false;
            if (!r || !r.ok) {
              if (stEl) stEl.textContent = "Attach failed: " + ((r && r.error) || "unknown error");
              return;
            }
            if (stEl) {
              stEl.textContent =
                "Attached in-place -> '" + r.slug + "' (" + (r.total_items || 0) + " items, " +
                (r.total_links || 0) + " links) at " + (r.target_workspace || r.target_locira_home || "target brain") +
                ". Click ▶ Start Trainer to begin.";
            }
            manualTopicPick = true;
            tf.topic = r.slug;
            saveTrainerForm();
            syncFormToDom();
            pollTrainerOnce();
          }).catch(function (err) {
            btn.disabled = false;
            if (stEl) stEl.textContent = "Attach failed: " + (err && err.message ? err.message : String(err));
          });
        };
      }

      state.refreshTrainerPull = refreshPullBrainOptions;
      refreshPullBrainOptions();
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
        if (state.openControlPanel) state.openControlPanel("trainer");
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

    // Unified Right-Edge Slide-Out Control Panel, Simple/Advanced Modes, Dream Lab & Collision Audit
    function setUiMode(isAdv) {
      document.body.classList.toggle("ui-advanced", !!isAdv);
      if ($("btnModeSimple")) $("btnModeSimple").classList.toggle("active", !isAdv);
      if ($("btnModeAdvanced")) $("btnModeAdvanced").classList.toggle("active", !!isAdv);
      try { localStorage.setItem("locira-ui-mode", isAdv ? "advanced" : "simple"); } catch (_) {}
      if (!isAdv) {
        var curTab = document.querySelector(".cp-tab.active");
        var tabName = curTab ? curTab.getAttribute("data-cp-tab") : "review";
        if (tabName === "trainer" || tabName === "retrace" || tabName === "brains") {
          setPanelTab("review");
        } else {
          renderPanelSubtabs(tabName);
        }
      } else {
        var curAdv = document.querySelector(".cp-tab.active");
        if (curAdv) renderPanelSubtabs(curAdv.getAttribute("data-cp-tab"));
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
        [$("panelBadge"), $("dockDreamBadge")].forEach(function (badge) {
          if (!badge) return;
          badge.textContent = String(props.length);
          badge.classList.toggle("hidden", props.length === 0);
        });
        if (st) st.textContent = props.length + " pending proposal(s)";
        var btnRejAll = $("btnRejectAllDreamProposals");
        if (btnRejAll) {
          btnRejAll.classList.toggle("hidden", props.length === 0);
          btnRejAll.textContent = "Reject All (" + props.length + ")";
          btnRejAll.disabled = false;
        }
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
            btnPatch.setAttribute("data-tip", "Apply Sandboxed Repo Patch|Applies this tested Dream Lab diff into your repository.");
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
            btnApp.setAttribute("data-tip", "Approve Proposal|Applies this Dream Lab memory consolidation or playbook update.");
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
          btnRej.setAttribute("data-tip", "Reject Proposal|Dismisses this Dream Lab proposal without altering memories.");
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
            rb.setAttribute("data-tip", "Rollback Dream Run|Undoes all memory merges and edges created during this Dream run.");
            rb.onclick = function () {
              FG.api.dreamRollback(base, r.id, r.store_target).then(function () {
                loadDreamRuns();
                loadDreamProposals();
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

    var PANEL_SUBTABS = {
      review: [
        { key: "proposals", label: "Proposals", tip: "Dream Proposals|Approve or reject staged Dream consolidations and repo patches." },
        { key: "pokes", label: "Attention Pokes", tip: "Attention Pokes|View, dispatch, snooze, or resolve open deadlines, SIM failures, and 2/3 lessons." },
        { key: "discoveries", label: "Discoveries", tip: "Curiosity Discoveries|Inspect, verify, or debunk self-researched findings." },
      ],
      dreamlab: [
        { key: "runs", label: "Dream Runs", tip: "Dream Runs & Explainer|See what Dreaming does, dream on active brains, and roll back Dream runs." },
        { key: "sleeplog", label: "Live Sleep Log", tip: "Live Sleep Log|Watch real-time consolidation, active-brain sweeps, and collision audit output." },
      ],
      settings: [
        { key: "dream", label: "Dreaming", tip: "Dreaming Settings|Configure write modes, sandbox backend, and consolidation limits." },
        { key: "sleep", label: "Sleep LLM", tip: "Sleep LLM Settings|Configure the consolidation language model, API key, and overnight window." },
        { key: "privacy", label: "Privacy", tip: "Privacy & Retrace|Configure redaction and Retrace flight playback defaults." },
        { key: "recall", label: "Recall", adv: true, tip: "Recall & Ranking|Tune 7 brain region weights, MMR diversity, and link thresholds." },
        { key: "curiosity", label: "Curiosity", adv: true, tip: "Proactive Curiosity|Tune curiosity pacing, autonomy, temperament, and self-model." },
        { key: "harnesses", label: "Harnesses", adv: true, tip: "Agent Harnesses|Select and test the agent executor (Hermes, Claude, Codex, etc.)." },
        { key: "alerts", label: "Alerts", adv: true, tip: "Attention & Alerts|Configure quiet hours, concurrency, and retry pacing." },
        { key: "system", label: "System", adv: true, tip: "Mastery Gate & System|Configure Mastery Gate thresholds, Session Watcher, Optimizer, and Retention." },
      ],
      trainer: [],
      retrace: [
        { key: "calls", label: "Recall Calls", tip: "Recall Calls|Replay recent recall paths across the 3D brain." },
        { key: "self", label: "Self-Model", tip: "Self-Model|Inspect and curate Locira's emergent taste and temperament." },
        { key: "sim", label: "Failure (SIM)", tip: "Failure Memory (SIM)|Track root-cause bugs, repair attempts, and missed predictions." },
        { key: "rsi", label: "Optimizer", tip: "Bounded Optimizer (RSI)|Inspect 5-gate CPU weight tuning runs." },
      ],
      brains: [
        { key: "list", label: "Brains & Projects", tip: "Brains & Projects|Activate/deactivate brains for Dreaming, clean noise, rename, or delete brains." },
        { key: "merge", label: "Merge Brains", tip: "Merge Brains|Combine two or more brains into an existing or brand-new brain." },
        { key: "packs", label: ".ctxpack Plugins", tip: "Portable .ctxpack Plugins|Export or import portable knowledge packs." },
        { key: "create", label: "Create Brain", tip: "Create Brain|Create a new isolated brain with system-noise guard and Hermes wiring." },
        { key: "help", label: "Help Guide", tip: "Help Guide|Overview of Locira's Dual-Brain architecture and controls." },
      ],
    };

    function setPanelSubtab(tabName, subKey) {
      var list = PANEL_SUBTABS[tabName] || [];
      var isAdv = document.body.classList.contains("ui-advanced");
      var visible = list.filter(function (s) { return isAdv || !s.adv; });
      if (!visible.length) return;
      var activeKey = subKey || state.panelSubtabs[tabName] || visible[0].key;
      if (!visible.some(function (s) { return s.key === activeKey; })) {
        activeKey = visible[0].key;
      }
      state.panelSubtabs[tabName] = activeKey;

      var subBar = $("cpSubtabs");
      if (subBar) {
        subBar.querySelectorAll(".cp-subtab").forEach(function (b) {
          b.classList.toggle("active", b.getAttribute("data-cp-subtab") === activeKey);
        });
      }

      var pane = document.querySelector('.cp-body > .cp-pane[data-cp-pane="' + tabName + '"]');
      if (pane) {
        pane.querySelectorAll(".cp-subpane[data-cp-subpane]").forEach(function (sp) {
          sp.classList.toggle("hidden", sp.getAttribute("data-cp-subpane") !== activeKey);
        });
      }

      var cpBody = document.querySelector("#controlPanel .cp-body");
      if (cpBody) cpBody.scrollTop = 0;

      if (tabName === "review") {
        if (activeKey === "proposals") loadDreamProposals();
        else if (activeKey === "pokes") mountOpsInto("opsHostReviewPokes", "pokes");
        else if (activeKey === "discoveries") mountOpsInto("opsHostReviewDiscoveries", "discoveries");
      } else if (tabName === "dreamlab") {
        updateDreamActiveTargetsUi();
        if (activeKey === "runs") loadDreamRuns();
      } else if (tabName === "settings") {
        state.settingsTab = activeKey;
        if (activeKey === "harnesses" && renderHarnessesPanel) renderHarnessesPanel();
      } else if (tabName === "retrace") {
        if (activeKey === "calls") {
          if ($("retraceDrawer")) $("retraceDrawer").classList.remove("hidden");
          loadTraces();
        } else if (activeKey === "self") {
          mountOpsInto("opsHostRtSelf", "self");
        } else if (activeKey === "sim") {
          mountOpsInto("opsHostRtSim", "sim");
        } else if (activeKey === "rsi") {
          mountOpsInto("opsHostRtRsi", "rsi");
        }
      } else if (tabName === "brains") {
        if ($("brainsModal")) $("brainsModal").classList.remove("hidden");
        if ($("helpModal")) $("helpModal").classList.remove("hidden");
        if (activeKey === "list" || activeKey === "merge" || activeKey === "packs" || activeKey === "create") renderBrainsModal();
      }
    }
    state.setPanelSubtab = setPanelSubtab;

    function renderPanelSubtabs(tabName, requestedSub) {
      var subBar = $("cpSubtabs");
      var list = PANEL_SUBTABS[tabName] || [];
      var isAdv = document.body.classList.contains("ui-advanced");
      var visible = list.filter(function (s) { return isAdv || !s.adv; });
      if (!subBar) return;
      subBar.innerHTML = "";
      if (!visible.length) {
        subBar.classList.add("hidden");
        return;
      }
      subBar.classList.remove("hidden");
      visible.forEach(function (s) {
        var btn = document.createElement("button");
        btn.type = "button";
        btn.className = "cp-subtab";
        btn.setAttribute("data-cp-subtab", s.key);
        if (s.tip) btn.setAttribute("data-tip", s.tip);
        btn.textContent = s.label;
        btn.onclick = function () { setPanelSubtab(tabName, s.key); };
        subBar.appendChild(btn);
      });
      setPanelSubtab(tabName, requestedSub || state.panelSubtabs[tabName]);
    }

    function setPanelTab(tabName, subtabName) {
      document.querySelectorAll(".cp-tab").forEach(function (t) {
        t.classList.toggle("active", t.getAttribute("data-cp-tab") === tabName);
      });
      document.querySelectorAll(".cp-body > .cp-pane").forEach(function (p) {
        p.classList.toggle("hidden", p.getAttribute("data-cp-pane") !== tabName);
      });
      var cpBody = document.querySelector("#controlPanel .cp-body");
      if (cpBody) cpBody.scrollTop = 0;

      if (tabName === "settings") {
        if ($("settingsMenu")) $("settingsMenu").classList.remove("hidden");
        populateHermesProfileSelect(state.savedHermesProfile);
      } else if (tabName === "trainer") {
        mountOpsInto("opsHostTrainer", "trainer");
        if (state.refreshTrainerPull) state.refreshTrainerPull();
      }
      renderPanelSubtabs(tabName, subtabName);
    }

    function openControlPanel(tabName, subtabName) {
      var panel = $("controlPanel");
      if (!panel) return;
      if (state.activeDockTab) closeDockPopover();
      panel.classList.remove("hidden");
      document.body.classList.add("panel-open");
      if ($("btnPanelToggle")) $("btnPanelToggle").classList.add("active");
      var target = tabName;
      if (!target) {
        var active = document.querySelector(".cp-tab.active");
        target = (active && !active.classList.contains("hidden")) ? active.getAttribute("data-cp-tab") : "review";
      }
      setPanelTab(target || "review", subtabName);
    }

    function closeControlPanel() {
      var panel = $("controlPanel");
      if (!panel || panel.classList.contains("hidden")) return;
      panel.classList.add("hidden");
      document.body.classList.remove("panel-open");
      if ($("btnPanelToggle")) $("btnPanelToggle").classList.remove("active");
    }

    state.openControlPanel = openControlPanel;
    state.closeControlPanel = closeControlPanel;

    document.querySelectorAll(".cp-tab").forEach(function (t) {
      t.onclick = function () { setPanelTab(t.getAttribute("data-cp-tab")); };
    });

    if ($("btnModeSimple")) $("btnModeSimple").onclick = function () { setUiMode(false); };
    if ($("btnModeAdvanced")) $("btnModeAdvanced").onclick = function () { setUiMode(true); };
    if ($("btnCloseControlPanel")) $("btnCloseControlPanel").onclick = function (e) {
      if (e) e.stopPropagation();
      closeControlPanel();
    };
    if ($("btnPanelToggle")) {
      $("btnPanelToggle").onclick = function (e) {
        if (e) e.stopPropagation();
        if (!$("controlPanel")) return;
        if ($("controlPanel").classList.contains("hidden")) {
          openControlPanel();
        } else {
          closeControlPanel();
        }
      };
    }

    if ($("btnRefreshDreamProposals")) $("btnRefreshDreamProposals").onclick = loadDreamProposals;
    if ($("btnRejectAllDreamProposals")) $("btnRejectAllDreamProposals").onclick = function () {
      var btn = $("btnRejectAllDreamProposals");
      var base = resolveDreamBase();
      if (!base) return;
      if (btn) {
        btn.disabled = true;
        btn.textContent = "Rejecting…";
      }
      FG.api.dreamRejectAll(base).then(function () {
        loadDreamProposals();
        loadBrain(state.filters.priv);
      }).catch(function () {
        if (btn) btn.disabled = false;
      });
    };
    if ($("btnRefreshDreamRuns")) $("btnRefreshDreamRuns").onclick = loadDreamRuns;

    // Collisions Only filter + Color Legend interactive controls
    function setCollisionEdgesOnly(onlyCollisions) {
      var cKeys = ["contradicts", "collides_at_limit", "incompatible_parameterization", "caveat_for"];
      var nKeys = ["supports", "causal", "associative"];
      cKeys.forEach(function (k) { state.filters.enabledEdgeTypes[k] = true; });
      nKeys.forEach(function (k) { state.filters.enabledEdgeTypes[k] = !onlyCollisions; });
      if (state.brain && state.brain.setEnabledEdgeTypes) {
        state.brain.setEnabledEdgeTypes(state.filters.enabledEdgeTypes);
      }
    }

    if ($("fCollisionsOnly")) {
      $("fCollisionsOnly").onchange = function (e) {
        state.filters.collisionsOnly = !!e.target.checked;
        setCollisionEdgesOnly(state.filters.collisionsOnly);
        if (state.brain && state.brain.setCollisionsOnly) {
          state.brain.setCollisionsOnly(state.filters.collisionsOnly);
        }
        applyFilters();
      };
    }

    function setLegendPinned(pinned) {
      state.legendPinned = !!pinned;
      var wrap = $("colorLegendWrap");
      if (wrap) wrap.classList.toggle("is-pinned", state.legendPinned);
      document.body.classList.toggle("legend-pinned", state.legendPinned);
      ["btnLegendPin", "btnLegendRailPin"].forEach(function (id) {
        var b = $(id);
        if (!b) return;
        b.classList.toggle("is-on", state.legendPinned);
        b.setAttribute("aria-pressed", state.legendPinned ? "true" : "false");
      });
      try {
        localStorage.setItem("locira-legend-pinned", state.legendPinned ? "1" : "0");
      } catch (_) {}
    }
    if ($("btnLegendPin")) {
      $("btnLegendPin").onclick = function () { setLegendPinned(!state.legendPinned); };
    }
    if ($("btnLegendRailPin")) {
      $("btnLegendRailPin").onclick = function (e) {
        e.stopPropagation();
        setLegendPinned(!state.legendPinned);
      };
    }
    try {
      setLegendPinned(localStorage.getItem("locira-legend-pinned") === "1");
    } catch (_) {
      setLegendPinned(false);
    }

    if ($("btnSolidStrings")) {
      $("btnSolidStrings").onclick = function () {
        state.filters.solidStrings = !state.filters.solidStrings;
        $("btnSolidStrings").classList.toggle("btn-accent", state.filters.solidStrings);
        if ($("legendRailSolidInd")) $("legendRailSolidInd").classList.toggle("is-on", state.filters.solidStrings);
        if (state.brain && state.brain.setSolidStrings) {
          state.brain.setSolidStrings(state.filters.solidStrings);
        }
        if (state.syncDockPopover) state.syncDockPopover();
      };
    }
    if ($("btnLegendAll")) {
      $("btnLegendAll").onclick = function () {
        state.settings.showCortex = true;
        state.settings.showBoss = true;
        state.settings.showInterns = true;
        state.settings.showTeam = true;
        if ($("setShowCortex")) $("setShowCortex").checked = true;
        if ($("setShowTeam")) $("setShowTeam").checked = true;
        saveSettingsLocal();

        Object.keys(state.filters.enabledRegions).forEach(function (k) {
          state.filters.enabledRegions[k] = true;
        });
        Object.keys(state.filters.enabledEdgeTypes).forEach(function (k) {
          state.filters.enabledEdgeTypes[k] = true;
        });
        state.filters.region = "all";
        state.filters.collisionsOnly = false;
        if ($("fRegion")) $("fRegion").value = "all";
        if ($("fCollisionsOnly")) $("fCollisionsOnly").checked = false;
        if (state.brain && state.brain.focusRegion) state.brain.focusRegion(null);
        if (state.brain && state.brain.setCollisionsOnly) state.brain.setCollisionsOnly(false);
        applyFilters();
        if (state.syncDockPopover) state.syncDockPopover();
      };
    }
    if ($("btnLegendCollisions")) {
      $("btnLegendCollisions").onclick = function () {
        state.filters.collisionsOnly = !state.filters.collisionsOnly;
        if ($("fCollisionsOnly")) $("fCollisionsOnly").checked = state.filters.collisionsOnly;
        setCollisionEdgesOnly(state.filters.collisionsOnly);
        if (state.brain && state.brain.setCollisionsOnly) {
          state.brain.setCollisionsOnly(state.filters.collisionsOnly);
        }
        applyFilters();
        if (state.syncDockPopover) state.syncDockPopover();
      };
    }
    renderColorLegend();

    // Top Brief Card Controls (Returned Memory Brief to LLM)
    if ($("topBriefToggleBtn")) {
      $("topBriefToggleBtn").onclick = function () {
        var card = $("topBriefCard");
        if (!card) return;
        if (card.classList.contains("hidden")) {
          if (state.lastRecallBrief) showTopRecallBrief(state.lastRecallBrief);
        } else {
          card.classList.add("hidden");
        }
      };
    }
    if ($("btnTopBriefPin")) {
      $("btnTopBriefPin").onclick = function () {
        state.topBriefPinned = !state.topBriefPinned;
        $("btnTopBriefPin").classList.toggle("is-on", state.topBriefPinned);
        $("btnTopBriefPin").setAttribute("aria-pressed", state.topBriefPinned ? "true" : "false");
        if (state.topBriefPinned && state.topBriefHideTimer) {
          clearTimeout(state.topBriefHideTimer);
          state.topBriefHideTimer = null;
        } else if (!state.topBriefPinned) {
          scheduleTopBriefAutoHide();
        }
      };
    }
    if ($("btnTopBriefCopy")) {
      $("btnTopBriefCopy").onclick = function () {
        var txt = ($("topBriefContent") && $("topBriefContent").textContent) || "";
        if (txt && navigator.clipboard && navigator.clipboard.writeText) {
          navigator.clipboard.writeText(txt);
          $("btnTopBriefCopy").textContent = "Copied \u2713";
          setTimeout(function () { if ($("btnTopBriefCopy")) $("btnTopBriefCopy").textContent = "Copy"; }, 1400);
        }
      };
    }
    if ($("btnTopBriefClose")) {
      $("btnTopBriefClose").onclick = function () {
        if ($("topBriefCard")) $("topBriefCard").classList.add("hidden");
      };
    }

    // Bottom Floating Quick-Access Dock + Auto-Dismissing Settings Popover
    var DOCK_TITLES = {
      brains: "Brains & Active Layers",
      recall: "Search, Live Recall & Returned Briefs",
      filter: "Memory Filters",
      view: "3D Scene & Camera",
      sleep: "Sleep Consolidation & Collision Audit",
      curiosity: "Proactive Curiosity & Active Workers",
      dreamlab: "Dream Proposals & Rollback",
      trainer: "Brain Trainer (Direct In-Place)",
      retrace: "Retrace Recall Flights",
      backup: "Backup, Export & Global Defaults",
      settings: "Preferences & Sleep LLM",
    };

    function closeDockPopover() {
      state.activeDockTab = null;
      var pop = $("dockPopover");
      if (pop) pop.classList.add("hidden");
      document.querySelectorAll("#quickDock .dock-btn[data-dock]").forEach(function (b) {
        b.classList.remove("active");
        b.setAttribute("aria-expanded", "false");
      });
    }

    function openDockPopover(tabKey) {
      if (!tabKey) return;
      if ($("uiTooltip")) $("uiTooltip").classList.add("hidden");
      if (state.activeDockTab === tabKey) {
        closeDockPopover();
        return;
      }
      closeControlPanel();
      state.activeDockTab = tabKey;
      document.querySelectorAll("#quickDock .dock-btn[data-dock]").forEach(function (b) {
        var active = b.getAttribute("data-dock") === tabKey;
        b.classList.toggle("active", active);
        b.setAttribute("aria-expanded", active ? "true" : "false");
      });
      var pop = $("dockPopover");
      if (pop) pop.classList.remove("hidden");
      renderDockPopover(tabKey);
    }

    function mkDockCheck(labelText, checked, onChange, tip) {
      var row = document.createElement("label");
      row.className = "set-row";
      row.style.cursor = "pointer";
      if (tip) row.setAttribute("data-tip", tip);
      var sp = document.createElement("span");
      sp.textContent = labelText;
      var inp = document.createElement("input");
      inp.type = "checkbox";
      inp.checked = !!checked;
      inp.onchange = function () { onChange(!!inp.checked); };
      row.appendChild(sp);
      row.appendChild(inp);
      return row;
    }

    function renderDockPopover(tabKey) {
      var titleEl = $("dockPopTitle");
      var body = $("dockPopBody");
      if (!body || !tabKey) return;
      var activeBtn = document.querySelector('#quickDock .dock-btn[data-dock="' + tabKey + '"]');
      var svgClone = activeBtn ? activeBtn.querySelector("svg") : null;
      if (titleEl) {
        titleEl.innerHTML = (svgClone ? svgClone.outerHTML : "") + "<span>" + (DOCK_TITLES[tabKey] || "Quick Settings") + "</span>";
      }
      body.innerHTML = "";
      var base = resolveDreamBase();

      if (tabKey === "brains") {
        var activeBrainId = FG.api.getActiveBrain();
        var curLayers = FG.api.getActiveLayers();

        var bSec = document.createElement("div");
        bSec.className = "dock-section-lbl";
        bSec.textContent = "Brains (View, Active Dream Scope, Clean, Merge, Delete)";
        body.appendChild(bSec);

        var qBrainSt = mkEl("div", "set-status", "");
        body.appendChild(qBrainSt);

        var bList = document.createElement("div");
        bList.className = "dock-list";
        (state.brains || []).forEach(function (b) {
          var isDreamActive = isBrainActiveEntry(b);
          var row = document.createElement("div");
          row.className = "dock-item-row" + (b.id === activeBrainId ? " active" : "");

          var main = document.createElement("div");
          main.className = "dock-item-main";
          var nm = document.createElement("div");
          nm.className = "dock-item-name";
          nm.textContent = (b.name || b.id) + (!b.trainer_slug && isDreamActive ? " ●" : "");
          var sub = document.createElement("div");
          sub.className = "dock-item-sub";
          var baseStats = b.stats ? (b.stats.items + "m · " + b.stats.links + "e") : b.id;
          sub.textContent = baseStats + (b.trainer_slug ? "" : (isDreamActive ? " · Active" : " · Inactive"));
          main.appendChild(nm);
          main.appendChild(sub);
          row.appendChild(main);

          var acts = document.createElement("div");
          acts.className = "dock-item-acts";

          if (!b.trainer_slug) {
            var bAct = document.createElement("button");
            bAct.type = "button";
            bAct.className = "dock-icon-btn" + (isDreamActive ? " btn-toggle-on" : "");
            bAct.textContent = isDreamActive ? "ON" : "OFF";
            bAct.setAttribute("data-tip", isDreamActive ? "Active Brain (Dreaming ON)|Click to deactivate so Dreaming & Auto-Sleep skip this brain." : "Inactive Brain (Skipped by Dreaming)|Click to activate so Dreaming & Auto-Sleep include this brain.");
            bAct.onclick = function () { toggleBrainActiveAction(b, qBrainSt); };
            acts.appendChild(bAct);
          }

          var bUse = document.createElement("button");
          bUse.type = "button";
          bUse.className = "dock-icon-btn" + (b.id === activeBrainId ? " btn-accent" : "");
          bUse.textContent = b.id === activeBrainId ? "Viewing" : "View";
          bUse.setAttribute("data-tip", "View Brain in 3D|Switches the 3D Living Brain canvas to inspect this brain.");
          bUse.onclick = function () { switchBrain(b.id); };
          acts.appendChild(bUse);

          var bRen = document.createElement("button");
          bRen.type = "button";
          bRen.className = "dock-icon-btn";
          bRen.setAttribute("data-tip", "Rename Brain|Edits this brain's display name.");
          bRen.textContent = "Rename";
          bRen.onclick = function () {
            var rk = "brain:" + b.id;
            state.renamingDockKey = state.renamingDockKey === rk ? null : rk;
            renderDockPopover("brains");
          };
          acts.appendChild(bRen);

          if (!b.trainer_slug) {
            var bNoise = document.createElement("button");
            bNoise.type = "button";
            bNoise.className = "dock-icon-btn";
            bNoise.textContent = "Clean";
            bNoise.setAttribute("data-tip", "Scan & Clean System Noise|Checks this brain for leaked OS/GPU/harness issues and lets you remove them.");
            bNoise.onclick = function () { runNoiseCleanAction(b, qBrainSt); };
            acts.appendChild(bNoise);
          }

          var bRet = document.createElement("button");
          bRet.type = "button";
          bRet.className = "dock-icon-btn";
          bRet.setAttribute("data-tip", "Retrain Directly (In-Place)|Attaches the Trainer directly to this brain.");
          bRet.textContent = "Train";
          bRet.onclick = function () {
            state.pendingTrainerPullKey = "brain:" + b.id;
            openDockPopover("trainer");
          };
          acts.appendChild(bRet);

          if (b.id !== "core" && !b.trainer_slug) {
            var bDel = document.createElement("button");
            bDel.type = "button";
            bDel.className = "dock-icon-btn btn-danger";
            bDel.textContent = "✕";
            bDel.setAttribute("data-tip", "Delete Brain|Permanently deletes this brain and its folder (asks for confirmation).");
            bDel.onclick = function () { confirmDeleteBrainAction(b, true, qBrainSt); };
            acts.appendChild(bDel);
          }

          row.appendChild(acts);
          bList.appendChild(row);

          if (state.renamingDockKey === "brain:" + b.id) {
            var renBox = document.createElement("div");
            renBox.className = "dock-inline-rename";
            var ri = document.createElement("input");
            ri.type = "text";
            ri.value = b.display_name || b.name || b.id;
            var rs = document.createElement("button");
            rs.type = "button";
            rs.className = "btn btn-sm btn-accent";
            rs.textContent = "Save";
            rs.setAttribute("data-tip", "Save New Brain Name|Saves the updated display name.");
            function saveDockBrainRename() {
              var nn = ri.value.trim();
              if (!nn || !base || !FG.api.renameBrain) return;
              rs.disabled = true;
              FG.api.renameBrain(base, b.id, nn).then(function (res) {
                rs.disabled = false;
                if (res && res.ok !== false && !res.error) {
                  state.renamingDockKey = null;
                  refreshBrainsList();
                }
              });
            }
            rs.onclick = saveDockBrainRename;
            ri.addEventListener("keydown", function (e) { if (e.key === "Enter") saveDockBrainRename(); });
            var rc = document.createElement("button");
            rc.type = "button";
            rc.className = "btn btn-sm";
            rc.textContent = "✕";
            rc.setAttribute("data-tip", "Cancel Rename|Closes inline rename.");
            rc.onclick = function () { state.renamingDockKey = null; renderDockPopover("brains"); };
            renBox.appendChild(ri);
            renBox.appendChild(rs);
            renBox.appendChild(rc);
            bList.appendChild(renBox);
          }
        });
        body.appendChild(bList);

        var lSec = document.createElement("div");
        lSec.className = "dock-section-lbl";
        lSec.textContent = "Active Layers in Current Brain";
        body.appendChild(lSec);

        var lList = document.createElement("div");
        lList.className = "dock-list";
        var permOn = curLayers.indexOf("permanent") !== -1;

        var pRow = document.createElement("div");
        pRow.className = "dock-item-row" + (permOn ? " active" : "");
        var pLbl = document.createElement("label");
        pLbl.className = "layer-toggle";
        pLbl.setAttribute("data-tip", "Toggle Permanent Memory Layer|Includes or hides permanent memories in the 3D view.");
        var pCb = document.createElement("input");
        pCb.type = "checkbox";
        pCb.checked = permOn;
        pCb.onchange = function () {
          var next = FG.api.getActiveLayers();
          var i = next.indexOf("permanent");
          if (pCb.checked && i === -1) next.push("permanent");
          if (!pCb.checked && i !== -1) next.splice(i, 1);
          applyActiveLayers(next);
        };
        pLbl.appendChild(pCb);
        pLbl.appendChild(mkEl("span", "layer-name", "Permanent Memory"));
        pLbl.appendChild(mkEl("span", "layer-count", String((state.permanentCounts && state.permanentCounts.items) || 0)));
        pRow.appendChild(pLbl);
        var pOnly = mkEl("button", "dock-icon-btn", "Only");
        pOnly.setAttribute("data-tip", "Solo Permanent Layer|Shows only the Permanent Memory layer.");
        pOnly.onclick = function () { applyActiveLayers(["permanent"]); };
        pRow.appendChild(pOnly);
        lList.appendChild(pRow);

        (state.projects || []).forEach(function (p) {
          var on = p.exists_on_disk !== false && curLayers.indexOf(p.uid) !== -1;
          var pr = document.createElement("div");
          pr.className = "dock-item-row" + (on ? " active" : "");
          var pl = document.createElement("label");
          pl.className = "layer-toggle";
          pl.setAttribute("data-tip", "Toggle Project Layer|Includes or hides memories from project '" + (p.name || p.uid) + "'.");
          var cb = document.createElement("input");
          cb.type = "checkbox";
          cb.checked = on;
          cb.disabled = p.exists_on_disk === false;
          cb.onchange = function () {
            var next = FG.api.getActiveLayers();
            var idx = next.indexOf(p.uid);
            if (cb.checked && idx === -1) next.push(p.uid);
            if (!cb.checked && idx !== -1) next.splice(idx, 1);
            applyActiveLayers(next);
          };
          pl.appendChild(cb);
          pl.appendChild(mkEl("span", "layer-name", p.name || p.uid));
          pl.appendChild(mkEl("span", "layer-count", String(p.items || 0)));
          pr.appendChild(pl);

          var pActs = document.createElement("div");
          pActs.className = "dock-item-acts";
          var bOnly = mkEl("button", "dock-icon-btn", "Only");
          bOnly.disabled = p.exists_on_disk === false;
          bOnly.setAttribute("data-tip", "Solo Project Layer|Views only this project layer.");
          bOnly.onclick = function () { applyActiveLayers([p.uid]); };
          pActs.appendChild(bOnly);
          var bPRen = mkEl("button", "dock-icon-btn", "Rename");
          bPRen.setAttribute("data-tip", "Rename Project Layer|Edits this project layer's display name.");
          bPRen.onclick = function () {
            var rk = "project:" + p.uid;
            state.renamingDockKey = state.renamingDockKey === rk ? null : rk;
            renderDockPopover("brains");
          };
          pActs.appendChild(bPRen);
          pr.appendChild(pActs);
          lList.appendChild(pr);

          if (state.renamingDockKey === "project:" + p.uid) {
            var prBox = document.createElement("div");
            prBox.className = "dock-inline-rename";
            var pri = document.createElement("input");
            pri.type = "text";
            pri.value = p.name || p.uid;
            var prs = mkEl("button", "btn btn-sm btn-accent", "Save");
            prs.setAttribute("data-tip", "Save Project Name|Applies the new project name.");
            function saveDockProjRename() {
              var nn = pri.value.trim();
              if (!nn || !base || !FG.api.renameProject) return;
              prs.disabled = true;
              FG.api.renameProject(base, p.uid, nn).then(function (res) {
                prs.disabled = false;
                if (res && res.ok !== false && !res.error) {
                  state.renamingDockKey = null;
                  refreshProjectsList();
                }
              });
            }
            prs.onclick = saveDockProjRename;
            pri.addEventListener("keydown", function (e) { if (e.key === "Enter") saveDockProjRename(); });
            var prc = mkEl("button", "btn btn-sm", "✕");
            prc.setAttribute("data-tip", "Cancel Rename|Closes inline rename.");
            prc.onclick = function () { state.renamingDockKey = null; renderDockPopover("brains"); };
            prBox.appendChild(pri);
            prBox.appendChild(prs);
            prBox.appendChild(prc);
            lList.appendChild(prBox);
          }
        });
        body.appendChild(lList);

        var bFooter = document.createElement("div");
        bFooter.className = "dock-pill-grid";
        bFooter.style.paddingTop = "3px";
        var bAllOn = mkEl("button", "btn btn-sm", "All Layers On");
        bAllOn.setAttribute("data-tip", "Enable All Layers|Turns on Permanent + all existing Project layers in the viewed brain.");
        bAllOn.onclick = function () {
          var next = ["permanent"];
          (state.projects || []).forEach(function (p) { if (p.exists_on_disk !== false) next.push(p.uid); });
          applyActiveLayers(next);
        };
        var bMergeOpen = mkEl("button", "btn btn-sm", "Merge Brains");
        bMergeOpen.setAttribute("data-tip", "Merge Multiple Brains|Opens the Merge Brains tool to combine 2+ brains into one.");
        bMergeOpen.onclick = function () {
          setUiMode(true);
          openControlPanel("brains", "merge");
        };
        var bMgr = mkEl("button", "btn btn-sm btn-accent", "Create / Manage \u2192");
        bMgr.setAttribute("data-tip", "Full Brain Manager|Opens Create, Merge, Noise Guard, .ctxpack Plugins, and Agent Wiring.");
        bMgr.onclick = function () {
          setUiMode(true);
          openControlPanel("brains", "list");
        };
        bFooter.appendChild(bAllOn);
        bFooter.appendChild(bMergeOpen);
        bFooter.appendChild(bMgr);
        body.appendChild(bFooter);
      } else if (tabKey === "view") {
        var pillGrid = document.createElement("div");
        pillGrid.className = "dock-pill-grid";

        function addLayerPill(label, isOn, onClick, tip) {
          var p = document.createElement("button");
          p.type = "button";
          p.className = "dock-quick-pill " + (isOn ? "is-on" : "");
          p.textContent = label;
          if (tip) p.setAttribute("data-tip", tip);
          p.onclick = function () {
            onClick();
            renderColorLegend();
            renderDockPopover("view");
          };
          pillGrid.appendChild(p);
        }

        addLayerPill("Brain Shell", state.settings.showCortex !== false, function () {
          state.settings.showCortex = !(state.settings.showCortex !== false);
          if ($("setShowCortex")) $("setShowCortex").checked = state.settings.showCortex;
          saveSettingsLocal();
        }, "Brain Outside (Cortex Shell)|Toggle translucent outer brain contour ON or OFF.");

        addLayerPill("Interns (7)", state.settings.showTeam !== false && state.settings.showInterns !== false, function () {
          var cur = state.settings.showTeam !== false && state.settings.showInterns !== false;
          state.settings.showInterns = !cur;
          state.settings.showTeam = !!(state.settings.showBoss !== false || state.settings.showInterns);
          if ($("setShowTeam")) $("setShowTeam").checked = state.settings.showTeam;
          saveSettingsLocal();
        }, "Specialist Interns|Toggle the 7 orbiting holographic region agents ON or OFF.");

        addLayerPill("Boss (Lead)", state.settings.showTeam !== false && state.settings.showBoss !== false, function () {
          var cur = state.settings.showTeam !== false && state.settings.showBoss !== false;
          state.settings.showBoss = !cur;
          state.settings.showTeam = !!(state.settings.showBoss || state.settings.showInterns !== false);
          if ($("setShowTeam")) $("setShowTeam").checked = state.settings.showTeam;
          saveSettingsLocal();
        }, "Boss (Executive Lead)|Toggle the Prefrontal Lead Researcher node ON or OFF.");

        addLayerPill("Solid Strings", !!state.filters.solidStrings, function () {
          if ($("btnSolidStrings")) $("btnSolidStrings").click();
        }, "Solid Strings|Render synapse strings opaque/solid for clear visibility.");

        body.appendChild(pillGrid);

        body.appendChild(mkDockCheck("Show Floating Labels", state.settings.showLabels !== false, function (v) {
          state.settings.showLabels = v;
          if ($("setShowLabels")) $("setShowLabels").checked = v;
          saveSettingsLocal();
        }, "Floating 3D Labels|Shows or hides region and agent tags in 3D space."));

        body.appendChild(mkDockCheck("Show Synapse Edges", state.settings.showEdges !== false, function (v) {
          state.settings.showEdges = v;
          if ($("setShowEdges")) $("setShowEdges").checked = v;
          saveSettingsLocal();
        }, "Synapse Strings|Shows or hides all neural tract lines in 3D."));

        body.appendChild(mkDockCheck("Auto-Rotate Brain", state.settings.autoRotate !== false, function (v) {
          state.settings.autoRotate = v;
          if ($("setAutoRotate")) $("setAutoRotate").checked = v;
          saveSettingsLocal();
        }, "Gentle Orbit|Slowly rotates the 3D brain when idle."));

        var rotRow = document.createElement("div");
        rotRow.className = "set-row";
        rotRow.dataset.tip = "Adjust how fast the 3D brain automatically orbits when idle.";
        rotRow.innerHTML = "<span>Orbit Speed (<b id='qdRotVal'>" + Number(state.settings.rotateSpeed || 0.08).toFixed(2) + "</b>)</span>";
        var rotInp = document.createElement("input");
        rotInp.type = "range";
        rotInp.min = "0";
        rotInp.max = "0.5";
        rotInp.step = "0.02";
        rotInp.value = String(state.settings.rotateSpeed != null ? state.settings.rotateSpeed : 0.08);
        rotInp.dataset.tip = "Drag to adjust idle 3D orbit speed (0 pauses rotation).";
        rotInp.oninput = function () {
          var v = Number(rotInp.value);
          state.settings.rotateSpeed = v;
          if ($("qdRotVal")) $("qdRotVal").textContent = v.toFixed(2);
          if ($("setRotateSpeed")) $("setRotateSpeed").value = v;
          if ($("valRotateSpeed")) $("valRotateSpeed").textContent = v.toFixed(2);
          saveSettingsLocal();
        };
        rotRow.appendChild(rotInp);
        body.appendChild(rotRow);

        var curZoom = state.brain && state.brain.getZoomNorm ? state.brain.getZoomNorm() : 0.58;
        var zoomRow = document.createElement("div");
        zoomRow.className = "set-row";
        zoomRow.dataset.tip = "Zoom the 3D camera closer to or farther from the brain.";
        zoomRow.innerHTML = "<span>Camera Zoom (<b id='qdZoomVal'>" + (0.6 + curZoom * 2.2).toFixed(1) + "\u00d7</b>)</span>";
        var zInp = document.createElement("input");
        zInp.type = "range";
        zInp.min = "0";
        zInp.max = "100";
        zInp.value = String(Math.round(curZoom * 100));
        zInp.dataset.tip = "Slide to zoom camera distance between 0.6x and 2.8x.";
        zInp.oninput = function () {
          var norm = Number(zInp.value) / 100;
          if (state.brain && state.brain.setZoomNorm) state.brain.setZoomNorm(norm);
          if ($("qdZoomVal")) $("qdZoomVal").textContent = (0.6 + norm * 2.2).toFixed(1) + "\u00d7";
          if ($("navZoomSlider")) $("navZoomSlider").value = zInp.value;
          if ($("navZoomVal")) $("navZoomVal").textContent = (0.6 + norm * 2.2).toFixed(1) + "\u00d7";
        };
        zoomRow.appendChild(zInp);
        body.appendChild(zoomRow);

        var vBtns = document.createElement("div");
        vBtns.className = "dock-pill-grid";
        vBtns.style.paddingTop = "4px";
        var bLay = mkEl("button", "btn btn-sm", (state.brain && state.brain.getLayoutMode && state.brain.getLayoutMode() === "semantic") ? "Brain Atlas" : "Semantic 3D");
        bLay.dataset.tip = "Switch between anatomical Brain Atlas layout and Semantic 3D clustering.";
        bLay.onclick = function () {
          if ($("btnLayout")) $("btnLayout").click();
          renderDockPopover("view");
        };
        var bHome = mkEl("button", "btn btn-sm", "Reset Camera");
        bHome.dataset.tip = "Reset the 3D camera position and zoom back to the home view.";
        bHome.onclick = function () { if ($("btnHome")) $("btnHome").click(); };
        var bRec = mkEl("button", "btn btn-sm", ($("btnRecordDemo") && $("btnRecordDemo").textContent) || "Record Video");
        bRec.dataset.tip = "Record or stop a WebM video capture of the 3D Living Brain canvas.";
        bRec.onclick = function () { if ($("btnRecordDemo")) $("btnRecordDemo").click(); };
        vBtns.appendChild(bLay);
        vBtns.appendChild(bHome);
        vBtns.appendChild(bRec);
        body.appendChild(vBtns);
      } else if (tabKey === "filter") {
        var rRow = document.createElement("div");
        rRow.className = "set-row";
        rRow.dataset.tip = "Filter visible 3D neurons to a specific brain region.";
        rRow.innerHTML = "<span>Brain Region</span>";
        var rSel = document.createElement("select");
        rSel.dataset.tip = "Choose All Regions or isolate neocortex, hippocampus, basal_ganglia, amygdala, or visual_cortex.";
        if ($("fRegion")) {
          Array.from($("fRegion").options).forEach(function (o) {
            var opt = document.createElement("option");
            opt.value = o.value;
            opt.textContent = o.textContent;
            rSel.appendChild(opt);
          });
          rSel.value = $("fRegion").value;
        }
        rSel.onchange = function () {
          if ($("fRegion")) {
            $("fRegion").value = rSel.value;
            $("fRegion").onchange({ target: { value: rSel.value } });
          }
          renderDockPopover("filter");
        };
        rRow.appendChild(rSel);
        body.appendChild(rRow);

        var tRow = document.createElement("div");
        tRow.className = "set-row";
        tRow.dataset.tip = "Filter visible 3D neurons by memory kind (fact, rule, warning, skill, lesson, etc.).";
        tRow.innerHTML = "<span>Category</span>";
        var tSel = document.createElement("select");
        tSel.dataset.tip = "Choose All Categories or filter to a specific memory kind.";
        if ($("fType")) {
          Array.from($("fType").options).forEach(function (o) {
            var opt = document.createElement("option");
            opt.value = o.value;
            opt.textContent = o.textContent;
            tSel.appendChild(opt);
          });
          tSel.value = $("fType").value;
        }
        tSel.onchange = function () {
          if ($("fType")) {
            $("fType").value = tSel.value;
            $("fType").onchange({ target: { value: tSel.value } });
          }
        };
        tRow.appendChild(tSel);
        body.appendChild(tRow);

        body.appendChild(mkDockCheck("Collisions Only", !!state.filters.collisionsOnly, function (v) {
          if ($("fCollisionsOnly")) {
            $("fCollisionsOnly").checked = v;
            $("fCollisionsOnly").onchange({ target: { checked: v } });
          }
        }, "Show Only Conflicting Memories|Isolates memories connected by active contradicts, collides_at_limit, parameterization, or caveat edges."));

        body.appendChild(mkDockCheck("Include Private Memories", !!state.filters.priv, function (v) {
          if ($("fPrivate")) {
            $("fPrivate").checked = v;
            $("fPrivate").onchange({ target: { checked: v } });
          }
        }, "Show Private Items|Reveals private-sensitivity items alongside normal ones."));

        if ($("fAsOf")) {
          var asOfRow = document.createElement("div");
          asOfRow.className = "set-row";
          asOfRow.dataset.tip = "Time-travel filter: inspect the brain as of a past date.";
          asOfRow.innerHTML = "<span>As-Of History</span>";
          var dWrap = document.createElement("div");
          dWrap.style.cssText = "display:flex;gap:4px;align-items:center;";
          var dInp = document.createElement("input");
          dInp.type = "date";
          dInp.value = $("fAsOf").value || "";
          dInp.dataset.tip = "Pick a historical date to inspect memory state at that time.";
          dInp.onchange = function () {
            $("fAsOf").value = dInp.value;
            $("fAsOf").onchange({ target: { value: dInp.value } });
          };
          var dClr = mkEl("button", "dock-icon-btn", "Now");
          dClr.dataset.tip = "Clear the historical date filter and return to live present state.";
          dClr.onclick = function () {
            dInp.value = "";
            if ($("btnAsOfClear")) $("btnAsOfClear").click();
          };
          dWrap.appendChild(dInp);
          dWrap.appendChild(dClr);
          asOfRow.appendChild(dWrap);
          body.appendChild(asOfRow);
        }

        var fFoot = document.createElement("div");
        fFoot.style.cssText = "display:flex;justify-content:space-between;align-items:center;padding-top:3px;";
        var cntTxt = ($("visCount") && $("visCount").textContent) ? $("visCount").textContent : "";
        fFoot.appendChild(mkEl("span", "set-status", cntTxt ? ("Visible: " + cntTxt) : ""));
        var bResetF = mkEl("button", "btn btn-sm", "Reset All Filters");
        bResetF.dataset.tip = "Reset region, category, collision, private, and date filters back to show all memories.";
        bResetF.onclick = function () {
          if ($("fType")) $("fType").value = "all";
          state.filters.type = "all";
          if ($("btnLegendAll")) $("btnLegendAll").click();
          renderDockPopover("filter");
        };
        fFoot.appendChild(bResetF);
        body.appendChild(fFoot);
      } else if (tabKey === "sleep") {
        var sBtns = document.createElement("div");
        sBtns.className = "dock-pill-grid";
        var bSleep = mkEl("button", "btn btn-sm btn-accent", ($("btnRunSleep") && $("btnRunSleep").textContent) || "Run Sleep Consolidation");
        bSleep.setAttribute("data-tip", "Run Sleep Consolidation|Deduplicates memories, builds links, and graduates 3/3 lessons on the selected layer(s).");
        bSleep.onclick = function () {
          if ($("btnRunSleep")) $("btnRunSleep").click();
          if ($("qdSleepStatus")) $("qdSleepStatus").textContent = "Running Sleep consolidation across active layer(s)…";
        };
        var bSleepAll = mkEl("button", "btn btn-sm", "Sleep All Projects");
        bSleepAll.setAttribute("data-tip", "Sleep Viewed Brain + All Projects|Runs Sleep across the currently viewed brain and its registered project layers.");
        bSleepAll.onclick = function () {
          if ($("btnRunSleepAll")) $("btnRunSleepAll").click();
          if ($("qdSleepStatus")) $("qdSleepStatus").textContent = "Running Sleep across active brain + all projects…";
        };
        var bAudit = mkEl("button", "btn btn-sm", "Collision Audit (Active)");
        bAudit.setAttribute("data-tip", "Collision Audit (Active Brains)|Audits only your Active Brains for contradictions and caveats (skips inactive brains).");
        bAudit.onclick = function () { triggerCollisionAudit("qdSleepStatus", bAudit, "active_brains"); };
        sBtns.appendChild(bSleep);
        sBtns.appendChild(bSleepAll);
        sBtns.appendChild(bAudit);
        body.appendChild(sBtns);

        var bProps = mkEl("button", "btn btn-sm", "Live Sleep Log \u2192");
        bProps.setAttribute("data-tip", "View Live Sleep Log|Opens the real-time Sleep & Dreaming log drawer.");
        bProps.onclick = function () {
          openControlPanel("dreamlab", "sleeplog");
        };
        var sExtra = document.createElement("div");
        sExtra.className = "dock-pill-grid";
        sExtra.appendChild(bProps);
        body.appendChild(sExtra);

        body.appendChild(mkDockCheck("Auto Dreaming Enabled", $("setDreamEnabled") ? !!$("setDreamEnabled").checked : true, function (v) {
          if ($("setDreamEnabled")) $("setDreamEnabled").checked = v;
          patchStore({ "dream.enabled": v });
        }, "Auto Dreaming|Runs safe consolidation and edge wiring on Active Brains during Sleep."));
        body.appendChild(mkDockCheck("Cross-Chunk Collision Audit", $("setDreamAuditEnabled") ? !!$("setDreamAuditEnabled").checked : true, function (v) {
          if ($("setDreamAuditEnabled")) $("setDreamAuditEnabled").checked = v;
          patchStore({ "dream.collision_audit_enabled": v });
        }, "Collision Audit|Detects conflicting rules and caveats across topic clusters during Sleep."));

        var stS = document.createElement("div");
        stS.id = "qdSleepStatus";
        stS.className = "set-status";
        stS.textContent = ($("sleepModelStatus") && $("sleepModelStatus").textContent) || "Ready for Sleep consolidation & collision audit.";
        body.appendChild(stS);
      } else if (tabKey === "curiosity") {
        var curInp2 = document.createElement("input");
        curInp2.type = "text";
        curInp2.placeholder = "Seed a question for Locira to research live…";
        curInp2.setAttribute("data-tip", "Seed Curiosity Question|Optional question to research immediately, or leave blank to pick the top open curiosity gap.");
        curInp2.value = ($("setCuriositySeedInput") && $("setCuriositySeedInput").value) || "";
        curInp2.style.cssText = "width:100%;padding:7px 10px;border-radius:10px;border:1px solid var(--border);background:rgba(255,255,255,0.08);color:var(--text);font:inherit;font-size:12px;";
        body.appendChild(curInp2);

        var curActRow = document.createElement("div");
        curActRow.className = "dock-pill-grid";
        var bCurRun = mkEl("button", "btn btn-sm btn-accent", "✦ Run Curiosity Cycle");
        bCurRun.setAttribute("data-tip", "Run Curiosity Cycle|Seeds your question (if typed) and launches a curiosity worker with a live pop-out terminal card.");
        bCurRun.onclick = function () {
          if ($("setCuriositySeedInput")) $("setCuriositySeedInput").value = curInp2.value;
          invokeCuriosityCycle({ question: curInp2.value.trim() || undefined });
          closeDockPopover();
        };
        curInp2.addEventListener("keydown", function (e) { if (e.key === "Enter") bCurRun.click(); });
        var bOpenDisc = mkEl("button", "btn btn-sm", "Discoveries \u2192");
        bOpenDisc.setAttribute("data-tip", "Browse Discoveries|Opens self-researched facts and hypotheses for review or verification.");
        bOpenDisc.onclick = function () { openControlPanel("review", "discoveries"); };
        curActRow.appendChild(bCurRun);
        curActRow.appendChild(bOpenDisc);
        body.appendChild(curActRow);

        body.appendChild(mkDockCheck("Proactive Curiosity Enabled", $("setCuriosityEnabled") ? !!$("setCuriosityEnabled").checked : false, function (v) {
          if ($("setCuriosityEnabled")) $("setCuriosityEnabled").checked = v;
          patchStore({ "curiosity.enabled": v });
        }, "Proactive Curiosity|Lets Locira scan thin stubs and schedule curiosity pokes automatically."));
        body.appendChild(mkDockCheck("Generate Dream Questions in Sleep", $("setCuriosityDreamInSleep") ? !!$("setCuriosityDreamInSleep").checked : false, function (v) {
          if ($("setCuriosityDreamInSleep")) $("setCuriosityDreamInSleep").checked = v;
          patchStore({ "curiosity.dream_questions_in_sleep": v });
        }, "Dream Questions in Sleep|Allows Sleep consolidation to queue follow-up curiosity questions."));

        var curActiveCount = Object.keys(state.curiosityCards || {}).length;
        var curSt = mkEl("div", "set-status", curActiveCount ? (curActiveCount + " active floating worker card(s) on screen.") : "Running curiosity scans pop out a draggable progress card with a pop-out terminal.");
        body.appendChild(curSt);
      } else if (tabKey === "dreamlab") {
        var activeDreamNames = (state.brains || [])
          .filter(function (b) { return !b.trainer_slug && isBrainActiveEntry(b); })
          .map(function (b) { return b.display_name || b.name || b.id; });
        var dlInfo = document.createElement("div");
        dlInfo.className = "dream-explainer";
        dlInfo.innerHTML =
          "<div><strong>What Dreaming Does:</strong> Deduplicates memories, graduates 3/3 lessons, and audits contradictions — <strong>only on Active Brains</strong> (inactive brains are skipped).</div>" +
          "<div class=\"dream-targets-bar\" data-tip=\"Active Dream Targets|Only these active brains run during Dreaming and Auto-Sleep. Manage in Brains.\">Active (" + activeDreamNames.length + "): " +
          (activeDreamNames.length ? activeDreamNames.join(", ") : "Shared Core") + "</div>";
        body.appendChild(dlInfo);

        var dlTop = document.createElement("div");
        dlTop.className = "dock-pill-grid";
        var bDlRun = mkEl("button", "btn btn-sm btn-accent", "✦ Dream Active Brains");
        bDlRun.setAttribute("data-tip", "Dream Active Brains Now|Runs Sleep Consolidation & Collision Audit strictly on Active Brains (skips inactive brains).");
        bDlRun.onclick = function () { runDreamActiveAction("qdDreamStatus", bDlRun); };
        var bDlAudit = mkEl("button", "btn btn-sm", "Collision Audit (Active)");
        bDlAudit.setAttribute("data-tip", "Collision Audit (Active Brains)|Scans topic clusters for contradictions strictly across Active Brains.");
        bDlAudit.onclick = function () { triggerCollisionAudit("qdDreamStatus", bDlAudit, "active_brains"); };
        var bDlRejAll = mkEl("button", "btn btn-sm hidden", "Reject All");
        bDlRejAll.setAttribute("data-tip", "Reject All Pending Proposals|Marks all pending Dream proposals as rejected.");
        bDlRejAll.onclick = function () {
          if (!base) return;
          bDlRejAll.disabled = true;
          FG.api.dreamRejectAll(base).then(function () {
            loadDreamProposals();
            renderDockPopover("dreamlab");
          });
        };
        var bDlOpen = mkEl("button", "btn btn-sm", "Full Dream Lab \u2192");
        bDlOpen.setAttribute("data-tip", "Open Full Dream Lab|Opens detailed Dream Runs, Rollback, and Live Sleep Log.");
        bDlOpen.onclick = function () { openControlPanel("dreamlab", "runs"); };
        dlTop.appendChild(bDlRun);
        dlTop.appendChild(bDlAudit);
        dlTop.appendChild(bDlRejAll);
        dlTop.appendChild(bDlOpen);
        body.appendChild(dlTop);

        var dlSt = document.createElement("div");
        dlSt.id = "qdDreamStatus";
        dlSt.className = "set-status";
        dlSt.textContent = "Loading pending proposals & recent runs…";
        body.appendChild(dlSt);

        var dlPropsBox = document.createElement("div");
        dlPropsBox.className = "dock-list";
        body.appendChild(dlPropsBox);

        if (base) {
          Promise.all([FG.api.dreamProposals(base, "pending"), FG.api.dreamRuns(base)]).then(function (pair) {
            if (!document.body.contains(dlPropsBox)) return;
            var props = (pair[0] && pair[0].proposals) || [];
            var runs = (pair[1] && pair[1].runs) || [];
            if (props.length) {
              bDlRejAll.classList.remove("hidden");
              bDlRejAll.textContent = "Reject All (" + props.length + ")";
            }
            dlSt.textContent = props.length + " pending proposal(s) · " + runs.length + " recent run(s)";
            dlPropsBox.innerHTML = "";
            props.slice(0, 5).forEach(function (p) {
              var row = document.createElement("div");
              row.className = "dock-item-row";
              var m = document.createElement("div");
              m.className = "dock-item-main";
              m.appendChild(mkEl("div", "dock-item-name", "#" + p.id + " · " + p.kind + " (" + p.target_store + ")"));
              m.appendChild(mkEl("div", "dock-item-sub", p.reason || ""));
              row.appendChild(m);
              var acts = document.createElement("div");
              acts.className = "dock-item-acts";
              var ba = mkEl("button", "dock-icon-btn btn-accent", p.kind === "repo_patch" ? "Apply" : "Approve");
              ba.dataset.tip = p.kind === "repo_patch"
                ? "Apply this proposed repository patch and mark proposal approved."
                : "Approve and commit this Dream proposal into memory.";
              ba.onclick = function () {
                var fn = p.kind === "repo_patch" ? FG.api.dreamApplyPatch : FG.api.dreamApprove;
                fn(base, p.id).then(function () { loadDreamProposals(); loadBrain(state.filters.priv); renderDockPopover("dreamlab"); });
              };
              var br = mkEl("button", "dock-icon-btn", "Reject");
              br.dataset.tip = "Reject and dismiss this Dream proposal without applying changes.";
              br.onclick = function () {
                FG.api.dreamReject(base, p.id).then(function () { loadDreamProposals(); renderDockPopover("dreamlab"); });
              };
              acts.appendChild(ba);
              acts.appendChild(br);
              row.appendChild(acts);
              dlPropsBox.appendChild(row);
            });
            if (!props.length && runs.length) {
              runs.slice(0, 4).forEach(function (r) {
                var rr = document.createElement("div");
                rr.className = "dock-item-row";
                var rm = document.createElement("div");
                rm.className = "dock-item-main";
                rm.appendChild(mkEl("div", "dock-item-name", "Run #" + r.id + " · " + r.store_target + " (" + r.status + ")"));
                rm.appendChild(mkEl("div", "dock-item-sub", (r.model || "") + " · ops: " + (r.ops_count || 0)));
                rr.appendChild(rm);
                if (r.status !== "rolled_back") {
                  var rActs = document.createElement("div");
                  rActs.className = "dock-item-acts";
                  var bRb = mkEl("button", "dock-icon-btn", "Rollback");
                  bRb.dataset.tip = "Revert all memory operations performed by this Dream run.";
                  bRb.onclick = function () {
                    FG.api.dreamRollback(base, r.id, r.store_target).then(function () { loadDreamProposals(); loadDreamRuns(); loadBrain(state.filters.priv); renderDockPopover("dreamlab"); });
                  };
                  rActs.appendChild(bRb);
                  rr.appendChild(rActs);
                }
                dlPropsBox.appendChild(rr);
              });
            }
          });
        } else {
          dlSt.textContent = "Live server required for Dream proposals.";
        }
      } else if (tabKey === "retrace") {
        var rtTop = document.createElement("div");
        rtTop.className = "dock-pill-grid";
        var bRtLast = mkEl("button", "btn btn-sm btn-accent", "Replay Last Flight");
        bRtLast.dataset.tip = "Animate camera flight along the most recent recall activation path.";
        bRtLast.disabled = !(state.traces && state.traces[0]);
        bRtLast.onclick = function () {
          if (state.traces && state.traces[0]) {
            selectRetraceCall(state.traces[0], true);
            closeDockPopover();
          }
        };
        var bRtOpen = mkEl("button", "btn btn-sm", "All Retrace Calls \u2192");
        bRtOpen.dataset.tip = "Open the full Retrace panel to inspect timing breakdown and memory scores.";
        bRtOpen.onclick = function () { setUiMode(true); openControlPanel("retrace", "calls"); };
        rtTop.appendChild(bRtLast);
        rtTop.appendChild(bRtOpen);
        body.appendChild(rtTop);

        if (state.traces && state.traces.length) {
          body.appendChild(mkEl("div", "dock-section-lbl", "Recent Recall Flights"));
          var rtList = document.createElement("div");
          rtList.className = "dock-list";
          state.traces.slice(0, 7).forEach(function (tr) {
            var row = document.createElement("div");
            row.className = "dock-item-row";
            var m = document.createElement("div");
            m.className = "dock-item-main";
            m.appendChild(mkEl("div", "dock-item-name", tr.query || tr.recall_id));
            m.appendChild(mkEl("div", "dock-item-sub", (tr.item_count || 0) + " items · " + Number(tr.total_ms || 0).toFixed(1) + " ms"));
            row.appendChild(m);
            var acts = document.createElement("div");
            acts.className = "dock-item-acts";
            var bRide = mkEl("button", "dock-icon-btn btn-accent", "Ride");
            bRide.dataset.tip = "Fly the camera along this recall trajectory node by node.";
            bRide.onclick = function () { selectRetraceCall(tr, true); closeDockPopover(); };
            var bBolt = mkEl("button", "dock-icon-btn", "Bolt");
            bBolt.dataset.tip = "Pulse synaptic lightning across the activated memories and show its brief.";
            bBolt.onclick = function () { replayTraceOnBrain(tr); showTopRecallBrief(tr); closeDockPopover(); };
            acts.appendChild(bRide);
            acts.appendChild(bBolt);
            row.appendChild(acts);
            rtList.appendChild(row);
          });
          body.appendChild(rtList);
        } else {
          body.appendChild(mkEl("div", "set-status", "No recall traces captured yet. Fire a Recall query first."));
        }
      } else if (tabKey === "backup") {
        body.appendChild(mkEl("div", "dock-section-lbl", "Brain Snapshots & Portable Packs"));
        var bGrid = document.createElement("div");
        bGrid.className = "dock-pill-grid";
        var bBk = mkEl("button", "btn btn-sm btn-accent", "⬇ Download Backup (.tar.gz)");
        bBk.dataset.tip = "Download a compressed .tar.gz snapshot of the active brain databases and settings.";
        bBk.onclick = function () { if ($("btnBackupBrain")) $("btnBackupBrain").click(); };
        var bRs = mkEl("button", "btn btn-sm", "⬆ Restore Backup");
        bRs.dataset.tip = "Restore a brain snapshot from a previously downloaded .tar.gz backup.";
        bRs.onclick = function () { if ($("btnRestoreBrain")) $("btnRestoreBrain").click(); };
        var bEx = mkEl("button", "btn btn-sm", "⬇ Export .ctxpack");
        bEx.dataset.tip = "Export shareable memories from the current brain as a portable .ctxpack file.";
        bEx.onclick = function () { if ($("btnExportPack")) $("btnExportPack").click(); };
        bGrid.appendChild(bBk);
        bGrid.appendChild(bRs);
        bGrid.appendChild(bEx);
        body.appendChild(bGrid);

        body.appendChild(mkEl("div", "dock-section-lbl", "Global Settings Profile"));
        var gGrid = document.createElement("div");
        gGrid.className = "dock-pill-grid";
        var bSvG = mkEl("button", "btn btn-sm btn-accent", "✓ Save Global Default");
        bSvG.dataset.tip = "Persist current visual and HUD settings as the global default for all brains.";
        bSvG.onclick = function () { if ($("btnSaveGlobalDefault")) $("btnSaveGlobalDefault").click(); };
        var bRstG = mkEl("button", "btn btn-sm", "↺ Reset Defaults");
        bRstG.dataset.tip = "Restore visual and HUD settings back to factory defaults.";
        bRstG.onclick = function () { if ($("btnResetDefaults")) $("btnResetDefaults").click(); };
        var bMgrP = mkEl("button", "btn btn-sm", "Install / Manage Packs \u2192");
        bMgrP.dataset.tip = "Open Brains -> Packs to import, install, or export .ctxpack bundles.";
        bMgrP.onclick = function () { setUiMode(true); openControlPanel("brains", "packs"); };
        gGrid.appendChild(bSvG);
        gGrid.appendChild(bRstG);
        gGrid.appendChild(bMgrP);
        body.appendChild(gGrid);

        body.appendChild(mkEl("div", "set-status", "Backups include SQLite databases, thumbnails, media assets, and settings."));
      } else if (tabKey === "recall") {
        var qInp = document.createElement("input");
        qInp.type = "search";
        qInp.placeholder = "Search loaded neurons OR press Enter to recall to LLM…";
        qInp.style.cssText = "width:100%;padding:7px 10px;border-radius:10px;border:1px solid var(--border);background:rgba(255,255,255,0.08);color:var(--text);font:inherit;font-size:12px;";
        var hitsBox = document.createElement("div");
        hitsBox.className = "dock-list hidden";

        function submitQuickRecall() {
          var q = qInp.value.trim();
          if (!q) return;
          if (base) {
            FG.api.recall(base, q).then(function (r) {
              if (r && (r.brief_text || r.memories || r.playbooks_and_rules)) {
                var cnt = (r.memories ? r.memories.length : 0) + (r.playbooks_and_rules ? r.playbooks_and_rules.length : 0) + (r.warnings ? r.warnings.length : 0);
                showTopRecallBrief({
                  recall_id: r.brief_id,
                  query: q,
                  total_ms: r.timing_ms && r.timing_ms.total_ms,
                  item_count: cnt,
                  brief_text: r.brief_text || buildFallbackBriefText((r.memories || []).map(function (m) { return m.id; })),
                });
              }
            });
          } else {
            runDemoTrace(q);
          }
          closeDockPopover();
        }
        qInp.addEventListener("keydown", function (e) { if (e.key === "Enter") submitQuickRecall(); });
        qInp.oninput = function () {
          var lq = qInp.value.trim().toLowerCase();
          hitsBox.innerHTML = "";
          if (!lq || !state.brain) { hitsBox.classList.add("hidden"); return; }
          var matches = state.brain.getAllNodes().filter(function (n) {
            return n.visible && n.item && n.item.sensitivity !== "secret" &&
              ((n.item.title || "").toLowerCase().includes(lq) || (n.item.text || "").toLowerCase().includes(lq));
          }).slice(0, 6);
          if (!matches.length) { hitsBox.classList.add("hidden"); return; }
          matches.forEach(function (n) {
            var b = document.createElement("button");
            b.type = "button";
            b.className = "dock-search-hit";
            b.innerHTML = "<span style='overflow:hidden;text-overflow:ellipsis;white-space:nowrap;'>" +
              String(n.item.title || "Memory").replace(/</g, "&lt;") +
              "</span><span class='sr-sub'>" + String(n.item.brain_region || "") + "</span>";
            b.onclick = function () {
              state.brain.flyTo(n);
              renderPopup(n);
              closeDockPopover();
            };
            hitsBox.appendChild(b);
          });
          hitsBox.classList.remove("hidden");
        };
        body.appendChild(qInp);
        body.appendChild(hitsBox);

        var rBtns = document.createElement("div");
        rBtns.className = "dock-pill-grid";
        var bFire = mkEl("button", "btn btn-sm btn-accent", "Fire Recall to LLM");
        bFire.dataset.tip = "Run live /v1/recall against the current brain, pulse activated nodes, and show the brief.";
        bFire.onclick = submitQuickRecall;
        var bLast = mkEl("button", "btn btn-sm", "Replay Last Trace");
        bLast.dataset.tip = "Replay the most recent recall activation trajectory on the 3D brain.";
        bLast.onclick = function () {
          if (state.traces && state.traces[0]) {
            replayTraceOnBrain(state.traces[0]);
            if (state.traces[0].brief_text) showTopRecallBrief(state.traces[0]);
            closeDockPopover();
          }
        };
        var bShowBrief = mkEl("button", "btn btn-sm", "Show Last Brief");
        bShowBrief.dataset.tip = "Re-open the top Recall Brief banner from the most recent query.";
        bShowBrief.disabled = !state.lastRecallBrief && !(state.traces && state.traces[0]);
        bShowBrief.onclick = function () {
          var targetRec = state.lastRecallBrief || (state.traces && state.traces[0]);
          if (targetRec) showTopRecallBrief(targetRec);
          closeDockPopover();
        };
        var bRetraceTab = mkEl("button", "btn btn-sm", "Retrace \u2192");
        bRetraceTab.dataset.tip = "Open the full Retrace panel to inspect detailed recall call graphs and scores.";
        bRetraceTab.onclick = function () {
          setUiMode(true);
          openControlPanel("retrace");
        };
        rBtns.appendChild(bFire);
        rBtns.appendChild(bLast);
        rBtns.appendChild(bShowBrief);
        rBtns.appendChild(bRetraceTab);
        body.appendChild(rBtns);

        if (state.traces && state.traces.length) {
          body.appendChild(mkEl("div", "dock-section-lbl", "Recent Recalls"));
          var trList = document.createElement("div");
          trList.className = "dock-list";
          state.traces.slice(0, 4).forEach(function (tr) {
            var row = document.createElement("div");
            row.className = "dock-item-row";
            var m = document.createElement("div");
            m.className = "dock-item-main";
            m.appendChild(mkEl("div", "dock-item-name", tr.query || tr.recall_id));
            m.appendChild(mkEl("div", "dock-item-sub", (tr.item_count || 0) + " items · " + Number(tr.total_ms || 0).toFixed(1) + " ms"));
            row.appendChild(m);
            var acts = document.createElement("div");
            acts.className = "dock-item-acts";
            var bPlay = mkEl("button", "dock-icon-btn", "Bolt");
            bPlay.dataset.tip = "Pulse this recall trajectory across its activated neurons and open the brief.";
            bPlay.onclick = function () { replayTraceOnBrain(tr); showTopRecallBrief(tr); closeDockPopover(); };
            var bViewB = mkEl("button", "dock-icon-btn", "Brief");
            bViewB.dataset.tip = "Display the recalled context brief for this query.";
            bViewB.onclick = function () { showTopRecallBrief(tr); closeDockPopover(); };
            acts.appendChild(bPlay);
            acts.appendChild(bViewB);
            row.appendChild(acts);
            trList.appendChild(row);
          });
          body.appendChild(trList);
        }

        if ($("setRecallBudget")) {
          var budRow = document.createElement("div");
          budRow.className = "set-row";
          budRow.innerHTML = "<span>Max Context Tokens</span>";
          var bInp = document.createElement("input");
          bInp.type = "number";
          bInp.min = "256";
          bInp.max = "32768";
          bInp.value = $("setRecallBudget").value || "2400";
          bInp.onchange = function () {
            $("setRecallBudget").value = bInp.value;
            patchStore({ "recall.max_tokens": Number(bInp.value) || 2400 });
          };
          budRow.appendChild(bInp);
          body.appendChild(budRow);
        }
        setTimeout(function () { if (document.body.contains(qInp)) qInp.focus(); }, 20);
      } else if (tabKey === "trainer") {
        var trInfo = mkEl("div", "set-status", "Checking autonomous trainers…");
        body.appendChild(trInfo);

        var trList = document.createElement("div");
        trList.className = "dock-list";
        body.appendChild(trList);

        body.appendChild(mkEl("div", "dock-section-lbl", "Attach Brain for Direct In-Place Retraining"));
        var ipSel = document.createElement("select");
        ipSel.style.cssText = "width:100%;padding:6px 8px;border-radius:9px;border:1px solid var(--border);background:rgba(15,23,42,0.85);color:var(--text);font:inherit;font-size:11.5px;";
        (state.brains || []).forEach(function (b) {
          var opt = document.createElement("option");
          opt.value = "brain:" + b.id;
          opt.textContent = "Brain: " + (b.name || b.id);
          ipSel.appendChild(opt);
        });
        (state.projects || []).forEach(function (p) {
          if (p.exists_on_disk === false) return;
          var opt = document.createElement("option");
          opt.value = "project:" + p.uid;
          opt.textContent = "Project: " + (p.name || p.uid) + " (" + (p.items || 0) + ")";
          ipSel.appendChild(opt);
        });
        if (state.pendingTrainerPullKey && Array.from(ipSel.options).some(function (o) { return o.value === state.pendingTrainerPullKey; })) {
          ipSel.value = state.pendingTrainerPullKey;
        }
        body.appendChild(ipSel);

        var ipFocus = document.createElement("input");
        ipFocus.type = "text";
        ipFocus.placeholder = "Optional additional focus / goal to expand…";
        ipFocus.style.cssText = "width:100%;padding:6px 9px;border-radius:9px;border:1px solid var(--border);background:rgba(255,255,255,0.07);color:var(--text);font:inherit;font-size:11.5px;";
        body.appendChild(ipFocus);

        var tBtns = document.createElement("div");
        tBtns.className = "dock-pill-grid";
        var bAttach = mkEl("button", "btn btn-sm btn-accent", "Attach In-Place & Open Trainer");
        bAttach.dataset.tip = "Attach an autonomous Brain Trainer directly to the selected brain or project.";
        bAttach.onclick = function () {
          var val = ipSel.value;
          if (!val || !base) return;
          var payload = { focus_question: ipFocus.value.trim() || undefined };
          if (val.indexOf("brain:") === 0) payload.source_brain_id = val.slice(6);
          else if (val.indexOf("project:") === 0) payload.source_project = val.slice(8);
          bAttach.disabled = true;
          trInfo.textContent = "Attaching trainer directly to target brain…";
          FG.api.trainerImportBrain(base, payload).then(function (r) {
            bAttach.disabled = false;
            if (!r || !r.ok) {
              trInfo.textContent = "Attach error: " + ((r && r.error) || "failed");
              return;
            }
            state.pendingTrainerPullKey = val;
            try {
              var saved = JSON.parse(localStorage.getItem("locira-trainer-form-v1") || "{}");
              saved.topic = r.slug;
              localStorage.setItem("locira-trainer-form-v1", JSON.stringify(saved));
            } catch (_) {}
            trInfo.textContent = "Attached in-place -> '" + r.slug + "' (" + (r.total_items || 0) + " items) ✓";
            setUiMode(true);
            openControlPanel("trainer");
          });
        };
        var bOpenTr = mkEl("button", "btn btn-sm", "Open Full Trainer Logs \u2192");
        bOpenTr.dataset.tip = "Open the full Trainer control panel with live cycle logs and configuration.";
        bOpenTr.onclick = function () {
          setUiMode(true);
          openControlPanel("trainer");
        };
        tBtns.appendChild(bAttach);
        tBtns.appendChild(bOpenTr);
        body.appendChild(tBtns);

        if (base && FG.api.trainerStatus) {
          FG.api.trainerStatus(base).then(function (r) {
            if (!document.body.contains(trInfo)) return;
            var list = (r && Array.isArray(r.trainers)) ? r.trainers : [];
            var active = list.filter(function (t) { return t.running; });
            if (!list.length) {
              trInfo.textContent = "No trainer attached yet. Pick any brain above to retrain it directly in-place.";
            } else if (active.length) {
              trInfo.textContent = "Live: " + active.map(function (t) { return t.slug + " (cycle " + (t.cycle || 0) + ")"; }).join(", ");
            } else {
              trInfo.textContent = list.length + " trainer(s) configured (ready for in-place start).";
            }
            trList.innerHTML = "";
            list.slice(0, 6).forEach(function (t) {
              var row = document.createElement("div");
              row.className = "dock-item-row" + (t.running ? " active" : "");
              var m = document.createElement("div");
              m.className = "dock-item-main";
              m.appendChild(mkEl("div", "dock-item-name", (t.running ? "● " : "") + t.slug + (t.in_place ? " [IN-PLACE]" : "")));
              var st = t.last_stats || {};
              m.appendChild(mkEl("div", "dock-item-sub", "Cycle " + (t.cycle || 0) + " · " + (st.items || 0) + " items"));
              row.appendChild(m);
              var acts = document.createElement("div");
              acts.className = "dock-item-acts";
              if (t.running) {
                var bStop = mkEl("button", "dock-icon-btn", "Stop");
                bStop.dataset.tip = "Stop this autonomous trainer loop.";
                bStop.onclick = function () {
                  FG.api.trainerStop(base, t.slug).then(function () { renderDockPopover("trainer"); });
                };
                acts.appendChild(bStop);
              } else {
                var bStart = mkEl("button", "dock-icon-btn btn-accent", "Start");
                bStart.dataset.tip = "Start this autonomous trainer loop to research and enrich memories.";
                bStart.onclick = function () {
                  bStart.disabled = true;
                  FG.api.trainerStart(base, { topic: t.slug }).then(function () { renderDockPopover("trainer"); });
                };
                acts.appendChild(bStart);
              }
              row.appendChild(acts);
              trList.appendChild(row);
            });
          });
        } else {
          trInfo.textContent = "Live server required for Brain Trainer status.";
        }
      } else if (tabKey === "settings") {
        var modeRow = document.createElement("div");
        modeRow.className = "set-row";
        modeRow.dataset.tip = "Switch between streamlined Simple mode and full-featured Advanced controls.";
        modeRow.innerHTML = "<span>Panel Complexity</span>";
        var seg = document.createElement("div");
        seg.className = "seg-ctrl";
        var isAdv = document.body.classList.contains("ui-advanced");
        var bSim = mkEl("button", "seg-btn" + (!isAdv ? " active" : ""), "Simple");
        bSim.dataset.tip = "Show streamlined HUD controls for everyday exploration.";
        bSim.onclick = function () { setUiMode(false); renderDockPopover("settings"); };
        var bAdv = mkEl("button", "seg-btn adv" + (isAdv ? " active" : ""), "Advanced");
        bAdv.dataset.tip = "Reveal all power-user controls: Merge, Dream Lab, Trainer, Retrace, and Tuning.";
        bAdv.onclick = function () { setUiMode(true); renderDockPopover("settings"); };
        seg.appendChild(bSim);
        seg.appendChild(bAdv);
        modeRow.appendChild(seg);
        body.appendChild(modeRow);

        body.appendChild(mkEl("div", "dock-section-lbl", "Sleep Language Model"));
        if ($("setSleepProvider")) {
          var pRow = document.createElement("div");
          pRow.className = "set-row";
          pRow.dataset.tip = "Select the LLM backend used for Sleep consolidation and Dreaming.";
          pRow.innerHTML = "<span>Provider</span>";
          var pSel = document.createElement("select");
          pSel.dataset.tip = "Choose your Sleep/Dream LLM provider.";
          Array.from($("setSleepProvider").options).forEach(function (o) {
            var opt = document.createElement("option");
            opt.value = o.value;
            opt.textContent = o.textContent;
            pSel.appendChild(opt);
          });
          pSel.value = $("setSleepProvider").value;
          pSel.onchange = function () {
            $("setSleepProvider").value = pSel.value;
            if ($("setSleepProvider").onchange) $("setSleepProvider").onchange({ target: { value: pSel.value } });
            renderDockPopover("settings");
          };
          pRow.appendChild(pSel);
          body.appendChild(pRow);
        }
        if ($("setSleepModel")) {
          var mRow = document.createElement("div");
          mRow.className = "set-row";
          mRow.dataset.tip = "Specify the model name/ID passed to the Sleep/Dream LLM provider.";
          mRow.innerHTML = "<span>Model ID</span>";
          var mInp = document.createElement("input");
          mInp.type = "text";
          mInp.value = $("setSleepModel").value || "";
          mInp.placeholder = "Model ID…";
          mInp.dataset.tip = "Enter the model identifier for Sleep consolidation and Dreaming.";
          mInp.oninput = function () { $("setSleepModel").value = mInp.value; };
          mRow.appendChild(mInp);
          body.appendChild(mRow);
        }
        if ($("setSleepApiBase")) {
          var aRow = document.createElement("div");
          aRow.className = "set-row";
          aRow.dataset.tip = "Set the OpenAI-compatible HTTP endpoint URL for Sleep/Dream inference.";
          aRow.innerHTML = "<span>API Base</span>";
          var aInp = document.createElement("input");
          aInp.type = "text";
          aInp.value = $("setSleepApiBase").value || "";
          aInp.placeholder = "http://127.0.0.1:8000/v1";
          aInp.dataset.tip = "Enter the base URL for the Sleep/Dream LLM server.";
          aInp.oninput = function () { $("setSleepApiBase").value = aInp.value; };
          aRow.appendChild(aInp);
          body.appendChild(aRow);
        }

        var sBtns = document.createElement("div");
        sBtns.className = "dock-pill-grid";
        var bSv = mkEl("button", "btn btn-sm", "Save Sleep");
        bSv.dataset.tip = "Save Sleep/Dream LLM provider, model, and endpoint settings.";
        bSv.onclick = function () { if ($("btnSaveSleepModel")) $("btnSaveSleepModel").click(); };
        var bTst = mkEl("button", "btn btn-sm", "Test LLM");
        bTst.dataset.tip = "Send a quick health check to verify the Sleep/Dream LLM responds.";
        bTst.onclick = function () { if ($("btnTestSleepModel")) $("btnTestSleepModel").click(); };
        var bFull = mkEl("button", "btn btn-sm btn-accent", "Open Full Settings \u2192");
        bFull.dataset.tip = "Open the complete Settings drawer (Graphics, Recall, Sleep LLM, Backup).";
        bFull.onclick = function () {
          openControlPanel("settings");
        };
        sBtns.appendChild(bSv);
        sBtns.appendChild(bTst);
        sBtns.appendChild(bFull);
        body.appendChild(sBtns);

        var llmSt = document.createElement("div");
        llmSt.id = "qdSettingsLlmStatus";
        llmSt.className = "set-status";
        llmSt.textContent = ($("sleepModelStatus") && $("sleepModelStatus").textContent) || "";
        body.appendChild(llmSt);
      }
    }

    state.syncDockPopover = function () {
      if (state.activeDockTab) renderDockPopover(state.activeDockTab);
    };

    document.querySelectorAll("#quickDock .dock-btn[data-dock]").forEach(function (btn) {
      btn.onclick = function (e) {
        e.stopPropagation();
        openDockPopover(btn.getAttribute("data-dock"));
      };
    });
    if ($("btnDockPopClose")) $("btnDockPopClose").onclick = closeDockPopover;
    document.addEventListener("pointerdown", function (e) {
      var target = e.target;
      var inClosest = function (sel) {
        return !!(target && target.closest && target.closest(sel));
      };
      if (state.activeDockTab && !inClosest("#quickDock, #dockPopover")) {
        closeDockPopover();
      }
      var panel = $("controlPanel");
      if (panel && !panel.classList.contains("hidden") &&
          !inClosest("#controlPanel, #btnPanelToggle, #dockPopover, #logViewerModal, #eventToastStack, #curiosityFloatLayer")) {
        closeControlPanel();
      }
    });
    document.addEventListener("keydown", function (e) {
      if (e.key === "Escape") {
        if (state.activeDockTab) closeDockPopover();
        if ($("controlPanel") && !$("controlPanel").classList.contains("hidden")) closeControlPanel();
      }
    });

    // Run Dreaming / Collision Audit triggers
    function runDreamActiveAction(statusElId, btnEl) {
      var base = resolveDreamBase();
      var stEl = $(statusElId);
      if (!base) {
        if (stEl) stEl.textContent = "Live server required.";
        return;
      }
      if (btnEl) btnEl.disabled = true;
      if (stEl) stEl.textContent = "Dreaming across Active Brains only…";
      if ($("sleepLogWrap")) $("sleepLogWrap").classList.remove("hidden");
      startSleepLogPolling();
      FG.api.dreamRunActive(base).then(function (r) {
        if (btnEl) btnEl.disabled = false;
        stopSleepLogPolling(true);
        if (!r || r.ok === false || r.error) {
          if (stEl) stEl.textContent = "Dream error: " + ((r && r.error) || "failed");
          return;
        }
        var activeCnt = (r.active_brains && r.active_brains.length) || 0;
        var skippedCnt = r.skipped_inactive || 0;
        if (stEl) {
          stEl.textContent = "Dreaming done on " + activeCnt + " active brain(s) (" + skippedCnt + " inactive skipped).";
        }
        loadDreamRuns();
        loadDreamProposals();
        loadBrain(state.filters.priv);
      }).catch(function (err) {
        if (btnEl) btnEl.disabled = false;
        stopSleepLogPolling(false);
        if (stEl) stEl.textContent = "Dream failed: " + err;
      });
    }

    function triggerCollisionAudit(statusElId, btnEl, scope) {
      var base = resolveDreamBase();
      var stEl = $(statusElId);
      if (!base) {
        if (stEl) stEl.textContent = "Live server required.";
        return;
      }
      if (btnEl) btnEl.disabled = true;
      if (stEl) {
        stEl.textContent = scope === "active_brains"
          ? "Running collision audit on Active Brains only…"
          : "Running topic-clustered collision audit…";
      }
      var req = (scope === "active_brains" && FG.api.dreamAuditActiveBrains)
        ? FG.api.dreamAuditActiveBrains(base)
        : FG.api.dreamAuditCollisions(base);
      req.then(function (r) {
        if (btnEl) btnEl.disabled = false;
        if (r && r.error) {
          if (stEl) stEl.textContent = "Audit error: " + r.error;
          return;
        }
        var skipNote = (r && r.skipped_inactive) ? (" (" + r.skipped_inactive + " inactive skipped)") : "";
        if (stEl) stEl.textContent = "Done — " + ((r && r.edges_upserted) || 0) + " collision edge(s) upserted" + skipNote + ".";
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
    if ($("btnRunDreamActive")) $("btnRunDreamActive").onclick = function () { runDreamActiveAction("dreamLabStatus", $("btnRunDreamActive")); };
    if ($("btnDreamAuditActive")) $("btnDreamAuditActive").onclick = function () { triggerCollisionAudit("dreamLabStatus", $("btnDreamAuditActive"), "active_brains"); };
    if ($("btnDreamChooseBrains")) $("btnDreamChooseBrains").onclick = function () { setUiMode(true); openControlPanel("brains", "list"); };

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
