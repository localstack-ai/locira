/* HUD wiring for Locira 3D Living Brain Visualizer, Live Firing & Mastery Tuner. */
(function () {
  "use strict";
  var FG = (window.FG = window.FG || {});
  var $ = function (id) { return document.getElementById(id); };

  var SETTINGS_KEY = "locira-brain-settings";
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
    data: null,
    filters: { region: "all", type: "all", priv: false, asOf: null },
    opsTab: "pokes",
    recalls: [],
    playbackSpeed: 1.0,
    settings: Object.assign({
      autoRotate: true,
      rotateSpeed: 0.08,
      showLabels: true,
      showTeam: true,
      showEdges: true,
      showCortex: true,
    }, JSON.parse(localStorage.getItem(SETTINGS_KEY) || "{}")),
  };

  function saveSettingsLocal() {
    localStorage.setItem(SETTINGS_KEY, JSON.stringify(state.settings));
    if (state.brain) state.brain.setSettings(state.settings);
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
    row("ID", "#" + it.id);
    row("Region", regInfo.label);
    row("Trust", Math.round((it.trust_score || 1) * 100) + "%");
    if (it.lesson_stage) {
      row("Mastery", it.lesson_stage + " (" + (it.success_count || 0) + " wins / " + (it.failure_count || 0) + " fails)");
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
        "Rerank: " + Number(bd.rerank || 0).toFixed(2) +
        " · Vec: " + Number(bd.vec_text || 0).toFixed(2) +
        " · BM25: " + Number(bd.bm25 || 0).toFixed(2) +
        " · Conv: +" + Number(bd.convergence || 0).toFixed(2) +
        " · Final: " + Number(bd.final_score || 0).toFixed(3) + "</div>";
      bdBox.appendChild(line);
    }

    $("popBody").textContent = secret ? "[secret — content hidden]" : (FG.redactText ? FG.redactText(it.text || it.snippet || "(no text)") : (it.text || it.snippet || "(no text)"));

    var mediaBox = $("popMedia");
    mediaBox.innerHTML = "";
    mediaBox.classList.add("hidden");
    if (!secret && it.media && state.data && state.data.baseUrl) {
      var url = state.data.baseUrl + it.media.url;
      mediaBox.classList.remove("hidden");
      if (it.media.kind === "image") {
        var img = document.createElement("img");
        img.src = url + "?thumb=1";
        mediaBox.appendChild(img);
      } else if (it.media.kind === "audio") {
        var aud = document.createElement("audio");
        aud.controls = true; aud.src = url; aud.style.width = "100%";
        mediaBox.appendChild(aud);
      } else if (it.media.kind === "video") {
        var vid = document.createElement("video");
        vid.controls = true; vid.preload = "metadata"; vid.src = url;
        mediaBox.appendChild(vid);
      }
    }

    var actBox = $("popActions");
    actBox.innerHTML = "";
    if (it.lesson_stage && state.data && state.data.baseUrl) {
      var btnWin = document.createElement("button");
      btnWin.className = "btn btn-accent";
      btnWin.textContent = "✓ Mark Win";
      btnWin.onclick = function () {
        FG.api.reportOutcome(state.data.baseUrl, it.id, "success").then(function () { loadBrain(state.filters.priv); });
      };
      var btnFail = document.createElement("button");
      btnFail.className = "btn";
      btnFail.textContent = "✕ Mark Fail";
      btnFail.onclick = function () {
        FG.api.reportOutcome(state.data.baseUrl, it.id, "failure").then(function () { loadBrain(state.filters.priv); });
      };
      actBox.appendChild(btnWin);
      actBox.appendChild(btnFail);
    }

    pop.classList.remove("hidden");
  }

  var LOBE_TIPS = {
    pfc: "Prefrontal Cortex (Executive)|Holds your active rules, preferences, goals, and upcoming deadline Comets.",
    hippocampus: "Hippocampus (Working Memory)|Stores recent project episodes, notes, and early 1/3 or 2/3 lessons still proving themselves.",
    neocortex: "Neocortex (Permanent Knowledge)|Stores long-term facts, architecture knowledge, and cross-project reference portals.",
    basal_ganglia: "Basal Ganglia (Proven Skills)|Stores graduated 3/3+ how-to playbooks that automatically fire on matching tasks.",
    occipital: "Occipital Lobe (Visual Cortex)|Stores screenshots, diagrams, images, and video keyframes.",
    temporal: "Temporal Lobe (Language & Audio)|Stores voice memos, transcripts, and ingested documents.",
    amygdala: "Amygdala (Safety & Alerts)|Holds failure warnings, anti-patterns, and low-trust quarantined memories.",
  };

  function renderRegionChips() {
    var box = $("regionChips");
    box.innerHTML = "";
    Object.keys(FG.REGIONS || {}).forEach(function (key) {
      var reg = FG.REGIONS[key];
      var btn = document.createElement("button");
      btn.className = "chip" + (state.filters.region === key ? "" : " off");
      btn.setAttribute("data-tip", LOBE_TIPS[key] || (reg.label + "|Filter & zoom camera into " + reg.label + "."));
      btn.innerHTML = '<span class="chip-dot" style="background:' + reg.color + '"></span>' + key.replace("_", " ");
      btn.onclick = function () {
        state.filters.region = state.filters.region === key ? "all" : key;
        $("fRegion").value = state.filters.region;
        state.brain.focusRegion(state.filters.region === "all" ? null : state.filters.region);
        applyFilters();
        renderRegionChips();
      };
      box.appendChild(btn);
    });
  }

  function applyFilters() {
    if (!state.brain || !state.data) return;
    var vis = state.brain.applyFilter(function (it) {
      if (!state.filters.priv && it.sensitivity === "private") return false;
      if (state.filters.region !== "all" && it.brain_region !== state.filters.region) return false;
      if (state.filters.type === "playbook" && it.kind !== "playbook" && it.kind !== "lesson") return false;
      if (state.filters.type === "ephemeral" && it.ephemeral !== 1) return false;
      if (state.filters.type === "pinned" && it.pinned !== 1) return false;
      return true;
    });
    $("visCount").textContent = vis + " / " + (state.data.items || []).length;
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
    $("firingStatus").textContent = "Brain Idle";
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

    handleTelemetryEvent({ type: "recall_start", query: query, intent: "demo_trace", source: "demo" });
    var edges = (state.data.edges || []).map(function (e) { return [e.src, e.dst]; });
    handleTelemetryEvent({ type: "intern_hit", intern: "permanent", color: "#60a5fa", node_ids: matched.slice(0, 2) });
    handleTelemetryEvent({ type: "intern_hit", intern: "archivist", color: "#fb923c", node_ids: matched.slice(0, 3) });
    handleTelemetryEvent({ type: "intern_hit", intern: "associator", color: "#a855f7", node_ids: matched.slice(1, 4) });
    handleTelemetryEvent({ type: "intern_hit", intern: "connector", color: "#34d399", node_ids: matched.slice(0, 2) });
    if (edges.length) handleTelemetryEvent({ type: "spreading_edge", edges: edges.slice(0, 6) });
    handleTelemetryEvent({ type: "rerank_done", selected_ids: matched.slice(0, 3), scores: {} });
    handleTelemetryEvent({ type: "brief_ready", total_ms: 1.4, item_count: matched.length });
  }

  function handleTelemetryEvent(ev) {
    if (!ev || !state.brain) return;
    var delayMult = 1.0 / (state.playbackSpeed || 1.0);
    if (ev.type === "recall_start") {
      if (ev.intent !== "sleep_consolidation") {
        state.brain.beginSearchFocus(ev.query);
        if ($("btnClearFocus")) $("btnClearFocus").classList.remove("hidden");
      }
      $("firingStatus").textContent = "Tracing: " + ev.intent;
      $("recallBar").classList.remove("hidden");
      $("rbLabel").textContent = "Recall: " + (ev.query || "").slice(0, 28);
      state.recalls.unshift({ query: ev.query, ts: new Date().toLocaleTimeString() });
      state.recalls = state.recalls.slice(0, 10);
      var sel = $("rbHistory");
      sel.innerHTML = '<option value="">Recent Recalls…</option>';
      state.recalls.forEach(function (r) {
        var o = document.createElement("option");
        o.value = r.query;
        o.textContent = r.ts + " · " + r.query.slice(0, 32);
        sel.appendChild(o);
      });
    } else if (ev.type === "intern_hit") {
      setTimeout(function () {
        if (ev.intern === "sleep") {
          state.brain.fireNodes(ev.node_ids, ev.color);
        } else {
          state.brain.fireFromIntern(ev.intern, ev.node_ids, ev.color);
        }
      }, Math.round(140 * delayMult));
    } else if (ev.type === "spreading_edge") {
      setTimeout(function () {
        state.brain.fireEdges(ev.edges, "#34d399");
      }, Math.round(520 * delayMult));
    } else if (ev.type === "convergence") {
      setTimeout(function () {
        state.brain.fireNodes(ev.node_ids, "#facc15");
      }, Math.round(850 * delayMult));
    } else if (ev.type === "rerank_done") {
      setTimeout(function () {
        state.brain.reportToResearcher(ev.selected_ids, "#ffffff", ev.scores);
      }, Math.round(1180 * delayMult));
    } else if (ev.type === "brief_ready") {
      setTimeout(function () {
        var ms = Number(ev.total_ms || 0).toFixed(1);
        if (state.brain.isSearchFrozen && state.brain.isSearchFrozen()) {
          $("firingStatus").textContent = "Frozen · " + (ev.item_count || 0) + " lit (" + ms + " ms)";
        } else {
          $("firingStatus").textContent = "Ready (" + ms + " ms)";
        }
      }, Math.round(1500 * delayMult));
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
      if ($("firingStatus")) {
        $("firingStatus").textContent = "Attention Poke: " + (ev.title || "").slice(0, 42);
      }
    } else if (ev.type === "curiosity_spark") {
      if (state.data && Array.isArray(state.data.items) && state.brain.fireNodes) {
        var neoIds = state.data.items
          .filter(function (it) { return it.brain_region === "neocortex" || it.id === ev.source_item_id; })
          .slice(0, 8)
          .map(function (it) { return it.id; });
        if (neoIds.length) state.brain.fireNodes(neoIds, "#38bdf8");
      }
      if ($("firingStatus")) {
        $("firingStatus").textContent = "Curiosity Spark: " + (ev.title || "").slice(0, 40);
      }
    } else if (ev.type === "discovery_ready") {
      if ($("firingStatus")) {
        $("firingStatus").textContent = "Discovery: " + (ev.title || "").slice(0, 42);
      }
      loadBrain(state.filters.priv);
    } else if (ev.type === "self_taste_updated") {
      if ($("opsDrawer") && !$("opsDrawer").classList.contains("hidden") && state.opsTab === "self") {
        renderOpsDrawer();
      }
    } else if (ev.type === "consolidation_migrate" || ev.type === "memory_created" || ev.type === "memory_quarantined") {
      loadBrain(state.filters.priv);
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

    if (!baseUrl) { $("storeSetStatus").textContent = "Demo mode"; return; }
    FG.api.loadSettings(baseUrl).then(function (s) {
      if (!s) return;
      $("storeSetStatus").textContent = "Connected to Locira Brain";
      function setR(id, valId, key) {
        if (s[key] != null) {
          $(id).value = s[key];
          if (valId) $(valId).textContent = Number(s[key]).toFixed(2);
        }
      }
      setR("setIntPerm", "valIntPerm", "interns.permanent");
      setR("setIntVis", "valIntVis", "interns.visual");
      setR("setIntArch", "valIntArch", "interns.archivist");
      setR("setIntAssoc", "valIntAssoc", "interns.associator");
      setR("setIntConn", "valIntConn", "interns.connector");
      setR("setIntHist", "valIntHist", "interns.historian");
      setR("setIntAud", "valIntAud", "interns.auditor");
      setR("setAlphaConv", "valAlphaConv", "recall.alpha_conv");
      setR("setNearDup", "valNearDup", "media.near_dup");
      setR("setLinkThresh", "valLinkThresh", "media.link_threshold");
      if (s["mastery.min_successes"] != null) $("setMinSucc").value = s["mastery.min_successes"];
      if (s["mastery.min_distinct_sessions"] != null) $("setMinSess").value = s["mastery.min_distinct_sessions"];
      if (s["mastery.min_trust"] != null) $("setMinTrust").value = s["mastery.min_trust"];
      if (s["mastery.quarantine_threshold"] != null) $("setQuarThresh").value = s["mastery.quarantine_threshold"];
      if (s["recall.default_token_budget"] != null) $("setTokenBudget").value = s["recall.default_token_budget"];
      if ($("setCuriosityEnabled") && s["curiosity.enabled"] != null) $("setCuriosityEnabled").checked = !!s["curiosity.enabled"];
      if ($("setCuriosityProactivity") && s["curiosity.proactivity"] != null) {
        var pv = Number(s["curiosity.proactivity"]);
        $("setCuriosityProactivity").value = pv;
        if ($("valCuriosityProactivity")) $("valCuriosityProactivity").textContent = pv.toFixed(2);
        if ($("valCuriosityBand")) {
          $("valCuriosityBand").textContent = pv <= 0 ? "silent" : (pv <= 0.35 ? "digest" : (pv <= 0.70 ? "selective" : "eager"));
        }
      }
      if ($("setCuriosityMaxDay") && s["curiosity.max_pokes_per_day"] != null) $("setCuriosityMaxDay").value = s["curiosity.max_pokes_per_day"];
      if ($("setCuriosityTemperament") && s["curiosity.base_temperament"] != null) $("setCuriosityTemperament").value = s["curiosity.base_temperament"];
      if ($("setSelfModelEnabled") && s["curiosity.self_model_enabled"] != null) $("setSelfModelEnabled").checked = !!s["curiosity.self_model_enabled"];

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

  function loadBrain(includePrivate) {
    return FG.api.load({ includePrivate: !!includePrivate, asOf: state.filters.asOf }).then(function (data) {
      state.data = data;
      var suffix = state.filters.asOf ? (" · As Of " + new Date(state.filters.asOf * 1000).toISOString().slice(0, 10)) : "";
      $("sourceBadge").textContent = data.source + " · " + data.items.length + " neurons" + suffix;
      state.brain.setData(data);
      renderRegionChips();
      applyFilters();
      updateStats();
      syncSettingsUI(data.baseUrl);
      if (data.baseUrl && !state.ws) {
        state.ws = FG.synapse.connectStream(data.baseUrl, handleTelemetryEvent);
      }
    });
  }

  function initTooltips() {
    var box = $("uiTooltip");
    if (!box) return;
    var curEl = null;

    function placeTip(x, y) {
      var pad = 12;
      var w = box.offsetWidth || 260;
      var h = box.offsetHeight || 72;
      var lx = Math.min(window.innerWidth - w - pad, x + 14);
      var ly = y + 16;
      if (ly + h > window.innerHeight - pad) ly = Math.max(pad, y - h - 12);
      box.style.left = Math.max(pad, lx) + "px";
      box.style.top = Math.max(pad, ly) + "px";
    }

    function showTip(el, x, y) {
      var raw = el.getAttribute("data-tip") || "";
      if (!raw) return;
      var parts = raw.split("|");
      box.innerHTML = "";
      if (parts.length > 1) {
        var tDiv = document.createElement("div");
        tDiv.className = "tip-title";
        tDiv.textContent = parts[0];
        var bDiv = document.createElement("div");
        bDiv.className = "tip-body";
        bDiv.textContent = parts.slice(1).join("|");
        box.appendChild(tDiv);
        box.appendChild(bDiv);
      } else {
        var sDiv = document.createElement("div");
        sDiv.className = "tip-body";
        sDiv.textContent = raw;
        box.appendChild(sDiv);
      }
      box.classList.remove("hidden");
      placeTip(x, y);
    }

    document.addEventListener("pointerover", function (e) {
      var el = e.target && e.target.closest ? e.target.closest("[data-tip]") : null;
      if (el) {
        curEl = el;
        var hoverBox = $("hoverTip");
        if (hoverBox) hoverBox.classList.add("hidden");
        showTip(el, e.clientX, e.clientY);
      } else if (curEl) {
        curEl = null;
        box.classList.add("hidden");
      }
    });
    document.addEventListener("pointermove", function (e) {
      if (curEl) placeTip(e.clientX, e.clientY);
    });
    document.addEventListener("pointerout", function (e) {
      if (curEl && (!e.relatedTarget || !curEl.contains(e.relatedTarget))) {
        var next = e.relatedTarget && e.relatedTarget.closest ? e.relatedTarget.closest("[data-tip]") : null;
        if (!next) { curEl = null; box.classList.add("hidden"); }
      }
    });
    document.addEventListener("pointerdown", function () {
      box.classList.add("hidden");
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
      onSelect: function (node) { renderPopup(node); },
    });
    state.brain = brain;
    brain.setSettings(state.settings);

    window.addEventListener("resize", function () { brain.resize(); });
    $("btnHome").onclick = function () { clearSearchFocusUI(); brain.resetView(); renderPopup(null); };
    $("btnResetView").onclick = function () { brain.resetView(); renderPopup(null); };
    if ($("btnClearFocus")) $("btnClearFocus").onclick = clearSearchFocusUI;
    window.addEventListener("keydown", function (e) {
      if (e.key === "Escape") {
        $("searchResults").classList.add("hidden");
        clearSearchFocusUI();
      }
    });
    $("popClose").onclick = function () { renderPopup(null); };
    $("btnGear").onclick = function () { $("settingsMenu").classList.toggle("hidden"); };
    $("btnLayout").onclick = function () {
      var next = brain.getLayoutMode() === "brain" ? "semantic" : "brain";
      brain.setLayoutMode(next);
      $("btnLayout").textContent = next === "brain" ? "Brain Atlas" : "Semantic 3D";
    };

    $("fRegion").onchange = function (e) {
      state.filters.region = e.target.value;
      brain.focusRegion(e.target.value === "all" ? null : e.target.value);
      applyFilters();
      renderRegionChips();
    };
    $("fType").onchange = function (e) { state.filters.type = e.target.value; applyFilters(); };
    $("fPrivate").onchange = function (e) { state.filters.priv = e.target.checked; loadBrain(state.filters.priv); };
    $("rbSpeed").onchange = function (e) { state.playbackSpeed = Number(e.target.value) || 1.0; };
    $("rbHistory").onchange = function (e) {
      if (e.target.value && state.data && state.data.baseUrl) {
        FG.api.recall(state.data.baseUrl, e.target.value);
      }
    };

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
        $("storeSetStatus").textContent = "Saving…";
        FG.api.saveSettings(state.data.baseUrl, patch).then(function (res) {
          $("storeSetStatus").textContent = res ? "Saved" : "Save error";
        });
      }
    }

    $("setAutoRotate").onchange = function (e) { state.settings.autoRotate = e.target.checked; saveSettingsLocal(); };
    $("setRotateSpeed").oninput = function (e) { state.settings.rotateSpeed = Number(e.target.value); $("valRotateSpeed").textContent = Number(e.target.value).toFixed(2); saveSettingsLocal(); };
    $("setShowLabels").onchange = function (e) { state.settings.showLabels = e.target.checked; saveSettingsLocal(); };
    if ($("setShowTeam")) $("setShowTeam").onchange = function (e) { state.settings.showTeam = e.target.checked; saveSettingsLocal(); };
    $("setShowEdges").onchange = function (e) { state.settings.showEdges = e.target.checked; saveSettingsLocal(); };
    $("setShowCortex").onchange = function (e) { state.settings.showCortex = e.target.checked; saveSettingsLocal(); };

    [
      ["setIntPerm", "valIntPerm", "interns.permanent"],
      ["setIntVis", "valIntVis", "interns.visual"],
      ["setIntArch", "valIntArch", "interns.archivist"],
      ["setIntAssoc", "valIntAssoc", "interns.associator"],
      ["setIntConn", "valIntConn", "interns.connector"],
      ["setIntHist", "valIntHist", "interns.historian"],
      ["setIntAud", "valIntAud", "interns.auditor"],
      ["setAlphaConv", "valAlphaConv", "recall.alpha_conv"],
      ["setNearDup", "valNearDup", "media.near_dup"],
      ["setLinkThresh", "valLinkThresh", "media.link_threshold"],
    ].forEach(function (tuple) {
      $(tuple[0]).oninput = function (e) { $(tuple[1]).textContent = Number(e.target.value).toFixed(2); };
      $(tuple[0]).onchange = function (e) { var p = {}; p[tuple[2]] = Number(e.target.value); patchStore(p); };
    });

    [
      ["setMinSucc", "mastery.min_successes"],
      ["setMinSess", "mastery.min_distinct_sessions"],
      ["setMinTrust", "mastery.min_trust"],
      ["setQuarThresh", "mastery.quarantine_threshold"],
      ["setTokenBudget", "recall.default_token_budget"],
    ].forEach(function (pair) {
      $(pair[0]).onchange = function (e) { var p = {}; p[pair[1]] = Number(e.target.value); patchStore(p); };
    });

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

    $("btnRunSleep").onclick = function () {
      var btn = $("btnRunSleep");
      var sleepBox = $("sleepStatus");
      if (!state.data || !state.data.baseUrl) {
        if (sleepBox) sleepBox.textContent = "Demo mode — start live Locira server to run sleep.";
        $("storeSetStatus").textContent = "Demo mode";
        return;
      }
      btn.disabled = true;
      btn.textContent = "Consolidating…";
      $("firingStatus").textContent = "Sleep Consolidation…";
      if (sleepBox) sleepBox.textContent = "Running sleep consolidation across memories…";
      $("storeSetStatus").textContent = "Running sleep consolidation…";

      FG.api.runSleep(state.data.baseUrl).then(function (r) {
        btn.disabled = false;
        btn.textContent = "Run Sleep Consolidation Now";
        if (!r) {
          if (sleepBox) sleepBox.textContent = "Sleep failed — check terminal logs.";
          $("storeSetStatus").textContent = "Sleep failed";
          $("firingStatus").textContent = "Brain Idle";
          return;
        }
        var modelTag = r.sleep_provider ? (" (" + r.sleep_provider + "/" + (r.sleep_model || "") + ")") : "";
        var summary = "Done" + modelTag + ": " +
          (r.items_reclassified || 0) + " sorted · +" +
          (r.links_created || 0) + " links · " +
          (r.llm_items_processed || 0) + " LLM · +" +
          (r.llm_lessons_extracted || 0) + " lessons · " +
          (r.duplicates_merged || 0) + " dupes · " +
          (r.lessons_graduated || 0) + " grad";
        if (r.sleep_warning) summary += " · Warning: " + r.sleep_warning;
        if (sleepBox) sleepBox.textContent = summary;
        $("storeSetStatus").textContent = summary;
        $("firingStatus").textContent = "Sleep Replay…";

        // Reload brain FIRST so neurons move into their new lobes, THEN run the 3D flash wave!
        loadBrain(state.filters.priv).then(function () {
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
            $("firingStatus").textContent = "Sleep Complete";
          }, 950);
        });
      });
    };

    loadBrain(false).then(function () { brain.start(); });

    function setOpsTabActive(tab) {
      state.opsTab = tab;
      [
        ["tabOpsPokes", "pokes"],
        ["tabOpsDiscoveries", "discoveries"],
        ["tabOpsSelf", "self"],
        ["tabOpsSim", "sim"],
        ["tabOpsRsi", "rsi"],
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
      var base = state.data && state.data.baseUrl;
      body.innerHTML = "";
      if (!base) {
        if (st) st.textContent = "Demo mode — start live Locira server for live Attention / SIM / RSI data.";
        return;
      }
      if (st) st.textContent = "Loading " + state.opsTab + "…";

      if (state.opsTab === "pokes") {
        FG.api.listPokes(base).then(function (res) {
          var pokes = (res && res.pokes) || [];
          if (st) st.textContent = pokes.length + " Attention poke(s)";
          body.innerHTML = "";
          if (!pokes.length) { body.appendChild(mkEl("div", "ops-card-meta", "No active pokes.")); return; }
          pokes.slice(0, 25).forEach(function (p) {
            var card = mkEl("div", "ops-card");
            card.appendChild(mkEl("div", "ops-card-title", "#" + p.id + " [" + p.kind + "] " + p.title));
            card.appendChild(mkEl("div", "ops-card-meta", "status=" + p.status + " · score=" + Number(p.score || 0).toFixed(2) + " · region=" + p.brain_region));
            card.appendChild(mkEl("div", "", p.body));
            var acts = mkEl("div", "ops-card-actions");
            var bDone = mkEl("button", "btn btn-sm", "Done");
            bDone.onclick = function () { FG.api.resolvePoke(base, p.id, "done").then(renderOpsDrawer); };
            var bSnooze = mkEl("button", "btn btn-sm", "Snooze 24h");
            bSnooze.onclick = function () { FG.api.resolvePoke(base, p.id, "snoozed", 24).then(renderOpsDrawer); };
            var bDry = mkEl("button", "btn btn-sm", "Dry-Run");
            bDry.onclick = function () {
              FG.api.dispatchPoke(base, p.id, true).then(function (d) {
                if (st && d) st.textContent = "Dry-Run [" + (d.executor || "none") + "]: " + (d.command_preview || "ok");
              });
            };
            acts.appendChild(bDone); acts.appendChild(bSnooze); acts.appendChild(bDry);
            card.appendChild(acts);
            body.appendChild(card);
          });
        });
      } else if (state.opsTab === "discoveries") {
        Promise.all([FG.api.curiosityStatus(base), FG.api.listDiscoveries(base)]).then(function (parts) {
          var cst = parts[0] || {};
          var discs = (parts[1] && parts[1].discoveries) || [];
          if (st) {
            st.textContent = (cst.enabled ? "Curiosity ON" : "Curiosity OFF") +
              " · band=" + (cst.band || "selective") +
              " · " + (cst.pokes_last_24h || 0) + "/" + (cst.max_pokes_per_day || 2) + " pokes/24h · " +
              discs.length + " discovery(ies)";
          }
          body.innerHTML = "";
          var seedBar = mkEl("div", "ops-card");
          seedBar.appendChild(mkEl("div", "ops-card-title", "Seed Curiosity Question"));
          var row = document.createElement("div");
          row.style.cssText = "display:flex;gap:6px;margin-top:6px;";
          var inp = document.createElement("input");
          inp.type = "text";
          inp.placeholder = "e.g. Why do miso and brown butter pair so well?";
          inp.style.cssText = "flex:1;padding:5px 8px;border-radius:6px;border:1px solid rgba(148,163,184,0.28);background:rgba(15,23,42,0.7);color:#e2e8f0;font-size:12px;";
          var bSeed = mkEl("button", "btn btn-sm btn-accent", "Seed");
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
            body.appendChild(mkEl("div", "ops-card-meta", "No self-researched discoveries yet. Enable Proactive Curiosity or seed a question above."));
            return;
          }
          discs.forEach(function (d) {
            var card = mkEl("div", "ops-card");
            card.appendChild(mkEl("div", "ops-card-title", "#" + d.id + " · " + d.title));
            card.appendChild(mkEl("div", "ops-card-meta",
              "score=" + Number(d.discovery_score || 0).toFixed(2) +
              " · trust=" + Number(d.trust_score || 0).toFixed(2) +
              (d.shared ? " · shared" : " · quiet") +
              (d.topic_path ? (" · " + d.topic_path) : "")));
            card.appendChild(mkEl("div", "", d.content));
            var acts = mkEl("div", "ops-card-actions");
            var bLove = mkEl("button", "btn btn-sm btn-accent", "Loved");
            bLove.onclick = function () {
              FG.api.discoveryFeedback(base, d.id, "loved").then(function () {
                loadBrain(state.filters.priv).then(function () {
                  if (state.brain && state.brain.lockInNode) state.brain.lockInNode(d.id, true);
                  if ($("firingStatus")) $("firingStatus").textContent = "Discovery locked into constellation ✓";
                });
                renderOpsDrawer();
              });
            };
            var bFlop = mkEl("button", "btn btn-sm", "Flopped");
            bFlop.onclick = function () {
              FG.api.discoveryFeedback(base, d.id, "flopped").then(function () {
                loadBrain(state.filters.priv).then(function () {
                  if (state.brain && state.brain.lockInNode) state.brain.lockInNode(d.id, false);
                  if ($("firingStatus")) $("firingStatus").textContent = "Discovery quarantined to Amygdala";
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
          if (!prof) { if (st) st.textContent = "Unable to load self profile."; return; }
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
                "valence=" + Number(tr.valence || 0).toFixed(2) +
                " · conf=" + Number(tr.confidence || 0).toFixed(2) +
                " · evidence=" + (tr.evidence_count || 1)));
              if (tr.rationale) card.appendChild(mkEl("div", "", tr.rationale));
              var acts = mkEl("div", "ops-card-actions");
              var bPrune = mkEl("button", "btn btn-sm", "✕ Prune");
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
          renderGroup("CHANGED MY MIND (SUPERSEDED)", prof.mind_changes, "evolved");
          if (!(prof.temperament || []).length && !(prof.likes || []).length && !(prof.dislikes || []).length && !(prof.curious_about || []).length) {
            body.appendChild(mkEl("div", "ops-card-meta", "Self-model is currently blank. Enable Emergent Self-Model in Tuner or record discovery feedback."));
          }
        });
      } else if (state.opsTab === "sim") {
        FG.api.listSim(base).then(function (res) {
          var probs = (res && res.problems) || [];
          if (st) st.textContent = probs.length + " SIM problem record(s)";
          body.innerHTML = "";
          if (!probs.length) { body.appendChild(mkEl("div", "ops-card-meta", "No SIM problems logged yet.")); return; }
          probs.forEach(function (rec) {
            var p = rec.problem || {};
            var atts = rec.attempts || [];
            var card = mkEl("div", "ops-card");
            card.appendChild(mkEl("div", "ops-card-title", p.code + " [" + p.status + " | " + (p.failure_class || "unknown") + "]"));
            card.appendChild(mkEl("div", "", p.root_cause));
            card.appendChild(mkEl("div", "ops-card-meta", atts.length + " attempt(s)" + (rec.aliases && rec.aliases.length ? " · aliases: " + rec.aliases.join(",") : "")));
            atts.slice(-2).forEach(function (a) {
              card.appendChild(mkEl("div", "ops-card-meta", "• " + (a.model_id || "model") + ": " + a.what + " (" + a.passed + "/" + a.total + ", missed=" + (a.missed || []).length + ")"));
            });
            body.appendChild(card);
          });
        });
      } else if (state.opsTab === "rsi") {
        FG.api.rsiStatus(base).then(function (res) {
          var runs = (res && res.runs) || [];
          var profs = (res && res.profiles) || [];
          if (st) st.textContent = profs.length + " profile(s), " + runs.length + " RSI run(s)";
          body.innerHTML = "";
          var ctrl = mkEl("div", "ops-card-actions");
          var bShadow = mkEl("button", "btn btn-sm", "CPU Tune (Shadow)");
          bShadow.onclick = function () { FG.api.rsiTuneCpu(base, false).then(renderOpsDrawer); };
          var bApply = mkEl("button", "btn btn-sm btn-accent", "CPU Tune & Apply");
          bApply.onclick = function () { FG.api.rsiTuneCpu(base, true).then(renderOpsDrawer); };
          ctrl.appendChild(bShadow); ctrl.appendChild(bApply);
          body.appendChild(ctrl);

          runs.forEach(function (r) {
            var card = mkEl("div", "ops-card");
            card.appendChild(mkEl("div", "ops-card-title", "Run #" + r.id + " [" + r.status + "] · " + r.mode));
            card.appendChild(mkEl("div", "ops-card-meta", r.target_model_id + " · score " + Number(r.baseline_score).toFixed(3) + " → " + Number(r.final_score).toFixed(3)));
            if (r.base_profile_id && r.status === "completed") {
              var acts = mkEl("div", "ops-card-actions");
              var bRb = mkEl("button", "btn btn-sm", "Rollback");
              bRb.onclick = function () { FG.api.rsiRollback(base, r.id).then(renderOpsDrawer); };
              acts.appendChild(bRb);
              card.appendChild(acts);
            }
            body.appendChild(card);
          });
        });
      }
    }

    if ($("btnRecordDemo")) {
      $("btnRecordDemo").onclick = function () {
        if (!FG.recorder) return;
        FG.recorder.toggle($("universeCanvas"), 15, function (recording, msg) {
          $("btnRecordDemo").classList.toggle("recording", recording);
          $("btnRecordDemo").textContent = recording ? "■ Stop" : "● Record";
          if (msg) $("firingStatus").textContent = msg;
        });
      };
    }

    if ($("btnOpsDrawer")) {
      $("btnOpsDrawer").onclick = function () {
        $("opsDrawer").classList.toggle("hidden");
        if (!$("opsDrawer").classList.contains("hidden")) renderOpsDrawer();
      };
    }
    if ($("btnCloseOps")) $("btnCloseOps").onclick = function () { $("opsDrawer").classList.add("hidden"); };
    if ($("tabOpsPokes")) $("tabOpsPokes").onclick = function () { setOpsTabActive("pokes"); };
    if ($("tabOpsDiscoveries")) $("tabOpsDiscoveries").onclick = function () { setOpsTabActive("discoveries"); };
    if ($("tabOpsSelf")) $("tabOpsSelf").onclick = function () { setOpsTabActive("self"); };
    if ($("tabOpsSim")) $("tabOpsSim").onclick = function () { setOpsTabActive("sim"); };
    if ($("tabOpsRsi")) $("tabOpsRsi").onclick = function () { setOpsTabActive("rsi"); };
    if ($("chkDemoMode")) {
      $("chkDemoMode").onchange = function () {
        FG.demoMode = !!$("chkDemoMode").checked;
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
  }

  window.addEventListener("DOMContentLoaded", boot);
})();
