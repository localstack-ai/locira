(function () {
  "use strict";
  var H = (window.__lociraHud = window.__lociraHud || {});
  var FG = (window.FG = window.FG || {});
  var $ = function (id) { return document.getElementById(id); };
  H.FG = FG;
  H.$ = $;
  function applyActiveLayers() { return H.applyActiveLayers && H.applyActiveLayers.apply(this, arguments); }
  function applyFilters() { return H.applyFilters && H.applyFilters.apply(this, arguments); }
  function closeControlPanel() { return H.closeControlPanel && H.closeControlPanel.apply(this, arguments); }
  function findNodeForEvent() { return H.findNodeForEvent && H.findNodeForEvent.apply(this, arguments); }
  function loadTraces() { return H.loadTraces && H.loadTraces.apply(this, arguments); }
  function openControlPanel() { return H.openControlPanel && H.openControlPanel.apply(this, arguments); }
  function openLogModal() { return H.openLogModal && H.openLogModal.apply(this, arguments); }
  function openLogPopout() { return H.openLogPopout && H.openLogPopout.apply(this, arguments); }
  function pollActiveCuriosityCards() { return H.pollActiveCuriosityCards && H.pollActiveCuriosityCards.apply(this, arguments); }
  function refreshBrainsList() { return H.refreshBrainsList && H.refreshBrainsList.apply(this, arguments); }
  function refreshProjectsList() { return H.refreshProjectsList && H.refreshProjectsList.apply(this, arguments); }
  function removeCuriosityCard() { return H.removeCuriosityCard && H.removeCuriosityCard.apply(this, arguments); }
  function renderRetraceList() { return H.renderRetraceList && H.renderRetraceList.apply(this, arguments); }
  function showEventNotification() { return H.showEventNotification && H.showEventNotification.apply(this, arguments); }
  function showTopRecallBrief() { return H.showTopRecallBrief && H.showTopRecallBrief.apply(this, arguments); }
  function switchBrain() { return H.switchBrain && H.switchBrain.apply(this, arguments); }
  function updateBrainLayersLabel() { return H.updateBrainLayersLabel && H.updateBrainLayersLabel.apply(this, arguments); }
  function updateStats() { return H.updateStats && H.updateStats.apply(this, arguments); }
  function updateTopInfoBar() { return H.updateTopInfoBar && H.updateTopInfoBar.apply(this, arguments); }
  function upsertCuriosityCard() { return H.upsertCuriosityCard && H.upsertCuriosityCard.apply(this, arguments); }
  function upsertTraceRecord() { return H.upsertTraceRecord && H.upsertTraceRecord.apply(this, arguments); }
  H.idleResetTimer = null;
  function scheduleIdleStatusReset(ms) {
    if (H.idleResetTimer) clearTimeout(H.idleResetTimer);
    H.idleResetTimer = setTimeout(function () {
      H.idleResetTimer = null;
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
    ollama: { base: "http://127.0.0.1:11434/v1", model: "qwen2.5:7b", models: ["qwen2.5:7b", "llama3.2:3b", "qwen3:8b"] },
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
    hasSavedDefault: false,
    trainerFormHadLocal: (function () {
      try { return !!localStorage.getItem(TRAINER_FORM_KEY); } catch (_) { return false; }
    })(),
    trainerServerDefaultsApplied: false,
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
      state.hasSavedDefault = !!s._has_saved_default;
      if ($("btnRestoreSavedDefault")) {
        $("btnRestoreSavedDefault").classList.toggle("hidden", !state.hasSavedDefault);
      }
      if ($("storeSetStatus")) {
        $("storeSetStatus").textContent = state.hasSavedDefault
          ? "Connected · Saved default template active (~/.locira/defaults/config.toml)"
          : "Connected · Changes save automatically (click Save as Default to snapshot a template)";
      }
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
      setR("setAmbDedupThreshold", "valAmbDedup", "ambient.dedup_threshold");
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
      setChk("setAmbLlmDistill", "ambient.llm_distill_enabled");
      setV("setAmbMaxCardChars", "ambient.max_card_chars");
      setChk("setAmbAntiPointer", "ambient.anti_pointer_strict");
      setChk("setAmbCaptureCorrections", "ambient.capture_corrections");
      setChk("setAmbCaptureLookups", "ambient.capture_tool_lookups");
      setV("setAmbProtectFreshDays", "ambient.protect_fresh_days");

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
          $("sleepKeyHint").textContent = (prov === "switchgear" || prov === "ollama" || prov === "openai_compatible")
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
    var lastPointerDownMs = 0;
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
      if (Date.now() - lastPointerDownMs < 350) return;
      var el = e.target && e.target.closest ? e.target.closest("[data-tip]") : null;
      if (!el) return;
      try {
        if (el.matches && !el.matches(":focus-visible")) return;
      } catch (_) {}
      var r = el.getBoundingClientRect();
      curEl = el;
      showTipNow(el, r.left + r.width * 0.5, r.bottom + 4);
    });
    document.addEventListener("focusout", function () { hideTip(); });
    document.addEventListener("scroll", function () { if (!box.classList.contains("hidden")) hideTip(); }, true);
    document.addEventListener("pointerdown", function () {
      lastPointerDownMs = Date.now();
      hideTip();
    });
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



  H.state = state;
  H.SETTINGS_KEY = SETTINGS_KEY;
  H.TRAINER_FORM_KEY = TRAINER_FORM_KEY;
  H.RESEARCH_PROFILE_PRESETS = RESEARCH_PROFILE_PRESETS;
  H.SLEEP_PRESETS = SLEEP_PRESETS;
  H.handleTelemetryEvent = handleTelemetryEvent;
  H.initTooltips = initTooltips;
  H.loadBrain = loadBrain;
  H.populateHermesProfileSelect = populateHermesProfileSelect;
  H.resolveBrainDisplayLabel = resolveBrainDisplayLabel;
  H.saveSettingsLocal = saveSettingsLocal;
  H.scheduleIdleStatusReset = scheduleIdleStatusReset;
  H.scheduleLiveBrainRefresh = scheduleLiveBrainRefresh;
  H.setFiringStatus = setFiringStatus;
  H.setSleepDatalist = setSleepDatalist;
  H.showCanvasTip = showCanvasTip;
  H.slugifyQuestionJs = slugifyQuestionJs;
  H.startLiveSyncPoll = startLiveSyncPoll;
  H.syncSettingsUI = syncSettingsUI;
  H.updateSleepProviderVisibility = updateSleepProviderVisibility;
})();
