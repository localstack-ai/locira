/* HUD wiring for Locira 3D Living Brain Visualizer, Live Firing & Mastery Tuner. */
(function () {
  "use strict";
  var H = (window.__lociraHud = window.__lociraHud || {});
  var FG = H.FG;
  var $ = H.$;
  var state = H.state;
  var SETTINGS_KEY = H.SETTINGS_KEY;
  var TRAINER_FORM_KEY = H.TRAINER_FORM_KEY;
  var RESEARCH_PROFILE_PRESETS = H.RESEARCH_PROFILE_PRESETS;
  function applyActiveLayers() { return H.applyActiveLayers && H.applyActiveLayers.apply(this, arguments); }
  function applyFilters() { return H.applyFilters && H.applyFilters.apply(this, arguments); }
  function buildFallbackBriefText() { return H.buildFallbackBriefText && H.buildFallbackBriefText.apply(this, arguments); }
  function clearSearchFocusUI() { return H.clearSearchFocusUI && H.clearSearchFocusUI.apply(this, arguments); }
  function closeControlPanel() { return H.closeControlPanel && H.closeControlPanel.apply(this, arguments); }
  function confirmDeleteBrainAction() { return H.confirmDeleteBrainAction && H.confirmDeleteBrainAction.apply(this, arguments); }
  function exitRetraceSession() { return H.exitRetraceSession && H.exitRetraceSession.apply(this, arguments); }
  function formatSleepSummary() { return H.formatSleepSummary && H.formatSleepSummary.apply(this, arguments); }
  function initTooltips() { return H.initTooltips && H.initTooltips.apply(this, arguments); }
  function invokeCuriosityCycle() { return H.invokeCuriosityCycle && H.invokeCuriosityCycle.apply(this, arguments); }
  function isBrainActiveEntry() { return H.isBrainActiveEntry && H.isBrainActiveEntry.apply(this, arguments); }
  function loadBrain() { return H.loadBrain && H.loadBrain.apply(this, arguments); }
  function loadDreamProposals() { return H.loadDreamProposals && H.loadDreamProposals.apply(this, arguments); }
  function loadDreamRuns() { return H.loadDreamRuns && H.loadDreamRuns.apply(this, arguments); }
  function loadTraces() { return H.loadTraces && H.loadTraces.apply(this, arguments); }
  function mkEl() { return H.mkEl && H.mkEl.apply(this, arguments); }
  function openControlPanel() { return H.openControlPanel && H.openControlPanel.apply(this, arguments); }
  function openHelpModal() { return H.openHelpModal && H.openHelpModal.apply(this, arguments); }
  function patchStore() { return H.patchStore && H.patchStore.apply(this, arguments); }
  function refreshBrainsList() { return H.refreshBrainsList && H.refreshBrainsList.apply(this, arguments); }
  function refreshProjectsList() { return H.refreshProjectsList && H.refreshProjectsList.apply(this, arguments); }
  function renderColorLegend() { return H.renderColorLegend && H.renderColorLegend.apply(this, arguments); }
  function renderHarnessesPanel() { return H.renderHarnessesPanel && H.renderHarnessesPanel.apply(this, arguments); }
  function renderInternLegend() { return H.renderInternLegend && H.renderInternLegend.apply(this, arguments); }
  function renderOpsDrawer() { return H.renderOpsDrawer && H.renderOpsDrawer.apply(this, arguments); }
  function renderPopup() { return H.renderPopup && H.renderPopup.apply(this, arguments); }
  function renderRetraceList() { return H.renderRetraceList && H.renderRetraceList.apply(this, arguments); }
  function renderRetraceMemories() { return H.renderRetraceMemories && H.renderRetraceMemories.apply(this, arguments); }
  function replayAfterSleep() { return H.replayAfterSleep && H.replayAfterSleep.apply(this, arguments); }
  function replayTraceOnBrain() { return H.replayTraceOnBrain && H.replayTraceOnBrain.apply(this, arguments); }
  function resolveDreamBase() { return H.resolveDreamBase && H.resolveDreamBase.apply(this, arguments); }
  function runAttentionTest() { return H.runAttentionTest && H.runAttentionTest.apply(this, arguments); }
  function runDemoTrace() { return H.runDemoTrace && H.runDemoTrace.apply(this, arguments); }
  function runDreamActiveAction() { return H.runDreamActiveAction && H.runDreamActiveAction.apply(this, arguments); }
  function runNoiseCleanAction() { return H.runNoiseCleanAction && H.runNoiseCleanAction.apply(this, arguments); }
  function runSleepAllAction() { return H.runSleepAllAction && H.runSleepAllAction.apply(this, arguments); }
  function saveSettingsLocal() { return H.saveSettingsLocal && H.saveSettingsLocal.apply(this, arguments); }
  function scheduleIdleStatusReset() { return H.scheduleIdleStatusReset && H.scheduleIdleStatusReset.apply(this, arguments); }
  function scheduleLiveBrainRefresh() { return H.scheduleLiveBrainRefresh && H.scheduleLiveBrainRefresh.apply(this, arguments); }
  function scheduleTopBriefAutoHide() { return H.scheduleTopBriefAutoHide && H.scheduleTopBriefAutoHide.apply(this, arguments); }
  function selectRetraceCall() { return H.selectRetraceCall && H.selectRetraceCall.apply(this, arguments); }
  function setCollisionEdgesOnly() { return H.setCollisionEdgesOnly && H.setCollisionEdgesOnly.apply(this, arguments); }
  function setFiringStatus() { return H.setFiringStatus && H.setFiringStatus.apply(this, arguments); }
  function setLegendPinned() { return H.setLegendPinned && H.setLegendPinned.apply(this, arguments); }
  function setMemPopupExpanded() { return H.setMemPopupExpanded && H.setMemPopupExpanded.apply(this, arguments); }
  function setOpsTabActive() { return H.setOpsTabActive && H.setOpsTabActive.apply(this, arguments); }
  function setRetraceDrawerView() { return H.setRetraceDrawerView && H.setRetraceDrawerView.apply(this, arguments); }
  function setUiMode() { return H.setUiMode && H.setUiMode.apply(this, arguments); }
  function showCanvasTip() { return H.showCanvasTip && H.showCanvasTip.apply(this, arguments); }
  function showTopRecallBrief() { return H.showTopRecallBrief && H.showTopRecallBrief.apply(this, arguments); }
  function startLiveSyncPoll() { return H.startLiveSyncPoll && H.startLiveSyncPoll.apply(this, arguments); }
  function startSleepLogPolling() { return H.startSleepLogPolling && H.startSleepLogPolling.apply(this, arguments); }
  function stopSleepLogPolling() { return H.stopSleepLogPolling && H.stopSleepLogPolling.apply(this, arguments); }
  function switchBrain() { return H.switchBrain && H.switchBrain.apply(this, arguments); }
  function syncNavbarZoom() { return H.syncNavbarZoom && H.syncNavbarZoom.apply(this, arguments); }
  function syncRetraceControls() { return H.syncRetraceControls && H.syncRetraceControls.apply(this, arguments); }
  function syncSettingsUI() { return H.syncSettingsUI && H.syncSettingsUI.apply(this, arguments); }
  function toggleBrainActiveAction() { return H.toggleBrainActiveAction && H.toggleBrainActiveAction.apply(this, arguments); }
  function triggerCollisionAudit() { return H.triggerCollisionAudit && H.triggerCollisionAudit.apply(this, arguments); }
  function updateSelectedSleepButtonLabel() { return H.updateSelectedSleepButtonLabel && H.updateSelectedSleepButtonLabel.apply(this, arguments); }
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
        if (H.idleResetTimer) {
          clearTimeout(H.idleResetTimer);
          H.idleResetTimer = null;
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

    if ($("btnCloseSettings")) $("btnCloseSettings").onclick = function () { if (state.closeControlPanel) state.closeControlPanel(); };
    $("btnGear").onclick = function () {
      if (state.openControlPanel) state.openControlPanel("settings", "dream");
    };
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
      ["setAmbDedupThreshold", "valAmbDedup", "ambient.dedup_threshold"],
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
      ["setAmbMaxCardChars", "ambient.max_card_chars"],
      ["setAmbProtectFreshDays", "ambient.protect_fresh_days"],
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
      ["setAmbLlmDistill", "ambient.llm_distill_enabled"],
      ["setAmbAntiPointer", "ambient.anti_pointer_strict"],
      ["setAmbCaptureCorrections", "ambient.capture_corrections"],
      ["setAmbCaptureLookups", "ambient.capture_tool_lookups"],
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
        $("storeSetStatus").textContent = "Saving full config as default template…";
        FG.api.saveSettingsAsDefault(state.data.baseUrl).then(function (r) {
          if (!r || r.error) {
            $("storeSetStatus").textContent = "Failed to save default template";
            return;
          }
          state.hasSavedDefault = true;
          if ($("btnRestoreSavedDefault")) $("btnRestoreSavedDefault").classList.remove("hidden");
          $("storeSetStatus").textContent = "Saved full config to ~/.locira/defaults/config.toml as default ✓";
        });
      };
    }

    if ($("btnRestoreSavedDefault")) {
      $("btnRestoreSavedDefault").onclick = function () {
        if (!state.data || !state.data.baseUrl) {
          $("storeSetStatus").textContent = "Live server required to restore saved defaults.";
          return;
        }
        if (!window.confirm("Restore this brain's settings from your saved default template (~/.locira/defaults/config.toml)?")) {
          return;
        }
        $("storeSetStatus").textContent = "Restoring saved default template…";
        FG.api.resetSettingsDefaults(state.data.baseUrl, "saved").then(function (r) {
          if (!r || r.error) {
            $("storeSetStatus").textContent = "Failed to restore saved default";
            return;
          }
          state.hasSavedDefault = !!r._has_saved_default;
          $("btnRestoreSavedDefault").classList.toggle("hidden", !state.hasSavedDefault);
          $("storeSetStatus").textContent = r._reset_mode === "saved"
            ? "Restored settings from ~/.locira/defaults/config.toml ✓"
            : "No saved default template found — restored factory defaults.";
          syncSettingsUI(state.data.baseUrl);
          loadBrain(state.filters.priv);
        });
      };
    }

    if ($("btnResetDefaults")) {
      $("btnResetDefaults").onclick = function () {
        if (!window.confirm("Factory-reset active Locira settings in this project and ~/.locira/config.toml? (Your saved default template in ~/.locira/defaults/config.toml will be preserved.)")) {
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
        $("storeSetStatus").textContent = "Resetting active settings to factory defaults…";
        FG.api.resetSettingsDefaults(state.data.baseUrl, "factory").then(function (r) {
          if (!r || r.error) {
            $("storeSetStatus").textContent = "Failed to reset defaults";
            return;
          }
          state.hasSavedDefault = !!r._has_saved_default;
          if ($("btnRestoreSavedDefault")) {
            $("btnRestoreSavedDefault").classList.toggle("hidden", !state.hasSavedDefault);
          }
          $("storeSetStatus").textContent = state.hasSavedDefault
            ? "Factory reset complete (saved default template preserved) ✓"
            : "Restored factory defaults in project and ~/.locira/config.toml ✓";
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
    H.closeDockPopover = closeDockPopover;
    H.openDockPopover = openDockPopover;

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
            if ($("btnClearAsOf")) $("btnClearAsOf").click();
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
        var slInfo = document.createElement("div");
        slInfo.className = "dream-diff-note";
        slInfo.innerHTML = "<strong>Sleep</strong> cleans up only the brain/layers you are viewing right now (merges duplicates, links ideas, promotes 3/3 lessons).";
        body.appendChild(slInfo);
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
        var bAudit = mkEl("button", "btn btn-sm", "Check Conflicts (Active)");
        bAudit.setAttribute("data-tip", "Check Conflicts (Active Brains)|Audits only your Active Brains for contradictions and caveats (skips inactive brains).");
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
        var bToDream = mkEl("button", "btn btn-sm", "Open Dream Lab \u2192");
        bToDream.setAttribute("data-tip", "Open Dream Lab|Opens Dream Lab to manage Active Brains, proposals, and run rollbacks.");
        bToDream.onclick = function () {
          openControlPanel("dreamlab", "runs");
        };
        var sExtra = document.createElement("div");
        sExtra.className = "dock-pill-grid";
        sExtra.appendChild(bProps);
        sExtra.appendChild(bToDream);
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
        var bDlAudit = mkEl("button", "btn btn-sm", "Check Conflicts (Active)");
        bDlAudit.setAttribute("data-tip", "Check Conflicts (Active Brains)|Scans topic clusters for contradictions strictly across Active Brains.");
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
        var bSvG = mkEl("button", "btn btn-sm btn-accent", "✓ Save as Default");
        bSvG.dataset.tip = "Save full active config to ~/.locira/defaults/config.toml as your persistent default template for future brains.";
        bSvG.onclick = function () { if ($("btnSaveGlobalDefault")) $("btnSaveGlobalDefault").click(); };
        var bRestG = null;
        if (state.hasSavedDefault) {
          bRestG = mkEl("button", "btn btn-sm", "↺ Load Saved Default");
          bRestG.dataset.tip = "Restore active settings from your saved default template (~/.locira/defaults/config.toml).";
          bRestG.onclick = function () { if ($("btnRestoreSavedDefault")) $("btnRestoreSavedDefault").click(); };
        }
        var bRstG = mkEl("button", "btn btn-sm", "↺ Factory Reset");
        bRstG.dataset.tip = "Reset active settings back to factory defaults (preserves your saved default template).";
        bRstG.onclick = function () { if ($("btnResetDefaults")) $("btnResetDefaults").click(); };
        var bMgrP = mkEl("button", "btn btn-sm", "Install / Manage Packs \u2192");
        bMgrP.dataset.tip = "Open Brains -> Packs to import, install, or export .ctxpack bundles.";
        bMgrP.onclick = function () { setUiMode(true); openControlPanel("brains", "packs"); };
        gGrid.appendChild(bSvG);
        if (bRestG) gGrid.appendChild(bRestG);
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
            var rowWrap = document.createElement("div");
            rowWrap.className = "dock-search-row";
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
            var bDel = document.createElement("button");
            bDel.type = "button";
            bDel.className = "rt-mem-del";
            bDel.title = "Delete Memory";
            bDel.textContent = "🗑";
            bDel.onclick = function (ev) {
              ev.stopPropagation();
              if (H.deleteMemoryItem) {
                H.deleteMemoryItem(n.item, {
                  hard: false,
                  onDeleted: function () { qInp.oninput(); },
                });
              }
            };
            rowWrap.appendChild(b);
            rowWrap.appendChild(bDel);
            hitsBox.appendChild(rowWrap);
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
        var mp = H.modelPicker;
        if (mp) {
          var detBar = document.createElement("div");
          detBar.className = "model-probe-bar";
          var bDet = mkEl("button", "btn btn-sm btn-accent", "⚡ Detect Local");
          bDet.dataset.tip = "Scan local ports (Switchgear, Ollama, llama.cpp, vLLM, LM Studio, Jan, SGLang, Infinity) and detect API types & models.";
          var dSrvSel = document.createElement("select");
          dSrvSel.dataset.tip = "Pick a detected local model server to auto-fill Provider, API Base, and Model dropdown.";
          var dBadge = document.createElement("span");
          dBadge.className = "model-api-badge hidden";
          detBar.appendChild(bDet);
          detBar.appendChild(dSrvSel);
          detBar.appendChild(dBadge);
          body.appendChild(detBar);

          mp.populateDetectedServerSelect(dSrvSel, state.detectedEndpoints, $("setSleepApiBase") ? $("setSleepApiBase").value.trim() : "");
          var curMatched = mp.findEndpointByUrl($("setSleepApiBase") ? $("setSleepApiBase").value.trim() : "");
          if (curMatched) mp.updateApiBadge(dBadge, curMatched);

          bDet.onclick = function () {
            if (!base) {
              mp.setStatusLine(llmSt, "Demo mode — start live server to detect models.", "err");
              return;
            }
            bDet.disabled = true;
            bDet.textContent = "Scanning…";
            var extras = $("setSleepApiBase") && $("setSleepApiBase").value.trim() ? [$("setSleepApiBase").value.trim()] : [];
            mp.discover(base, extras, true).then(function (res) {
              bDet.disabled = false;
              bDet.textContent = "⚡ Detect Local";
              var eps = (res && res.endpoints) || [];
              if (document.body.contains(dSrvSel)) {
                mp.populateDetectedServerSelect(dSrvSel, eps, $("setSleepApiBase") ? $("setSleepApiBase").value.trim() : "");
              }
              mp.setStatusLine(
                llmSt,
                eps.length ? ("Found " + eps.length + " local server(s). Pick one above.") : "No local model servers found on default ports.",
                eps.length ? "ok" : "info"
              );
            });
          };

          dSrvSel.onchange = function () {
            var idx = parseInt(dSrvSel.value, 10);
            var ep = isFinite(idx) ? state.detectedEndpoints[idx] : null;
            if (!ep) return;
            var nextProv = ep.sleep_provider || "openai_compatible";
            if ($("setSleepProvider")) {
              $("setSleepProvider").value = Array.from($("setSleepProvider").options).some(function (o) { return o.value === nextProv; }) ? nextProv : "openai_compatible";
              if (H.updateSleepProviderVisibility) H.updateSleepProviderVisibility($("setSleepProvider").value);
            }
            if ($("setSleepApiBase")) $("setSleepApiBase").value = ep.api_base || ep.origin || "";
            var chatModels = mp.filterModelsForRole(ep.models, "chat");
            if (H.setSleepDatalist) H.setSleepDatalist(chatModels.map(function (m) { return m.id; }));
            if (chatModels.length && $("setSleepModel")) $("setSleepModel").value = chatModels[0].id;
            if (H.patchStore) {
              H.patchStore({
                "sleep.provider": $("setSleepProvider") ? $("setSleepProvider").value : nextProv,
                "sleep.api_base": $("setSleepApiBase") ? $("setSleepApiBase").value.trim() : "",
                "sleep.model": $("setSleepModel") ? $("setSleepModel").value.trim() : "",
              });
            }
            renderDockPopover("settings");
          };

          if (!state.detectedAt && base) {
            mp.discover(base, $("setSleepApiBase") && $("setSleepApiBase").value.trim() ? [$("setSleepApiBase").value.trim()] : [], false).then(function (res) {
              if (document.body.contains(dSrvSel) && res && Array.isArray(res.endpoints)) {
                mp.populateDetectedServerSelect(dSrvSel, res.endpoints, $("setSleepApiBase") ? $("setSleepApiBase").value.trim() : "");
                var cm = mp.findEndpointByUrl($("setSleepApiBase") ? $("setSleepApiBase").value.trim() : "");
                if (cm) mp.updateApiBadge(dBadge, cm);
              }
            });
          }
        }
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
        if ($("setSleepApiBase")) {
          var aRow = document.createElement("div");
          aRow.className = "set-row";
          aRow.dataset.tip = "Set the HTTP endpoint URL for Sleep/Dream inference and click Probe to detect its API type and models.";
          aRow.innerHTML = "<span>API Base</span>";
          var aWrap = document.createElement("div");
          aWrap.className = "set-wide-row";
          var aInp = document.createElement("input");
          aInp.type = "text";
          aInp.value = $("setSleepApiBase").value || "";
          aInp.placeholder = "http://127.0.0.1:11434/v1";
          aInp.dataset.tip = "Enter the base URL for the Sleep/Dream LLM server.";
          aInp.oninput = function () { $("setSleepApiBase").value = aInp.value; };
          var bProbeD = mkEl("button", "btn btn-sm", "Probe");
          bProbeD.dataset.tip = "Probe this endpoint URL to fingerprint its API type and list served models.";
          bProbeD.onclick = function () {
            var probeUrl = aInp.value.trim();
            if ($("setSleepApiBase")) $("setSleepApiBase").value = probeUrl;
            if (!base || !probeUrl) {
              if (H.setSleepModelStatus) H.setSleepModelStatus("Enter an API Base URL first.", "err");
              return;
            }
            bProbeD.disabled = true;
            bProbeD.textContent = "Probing…";
            var provHint = $("setSleepProvider") ? $("setSleepProvider").value : "auto";
            var keyHint = $("setSleepApiKey") ? $("setSleepApiKey").value.trim() : "";
            mp.probe(base, probeUrl, provHint, keyHint).then(function (ep) {
              bProbeD.disabled = false;
              bProbeD.textContent = "Probe";
              if (ep && (ep.ok || (ep.models && ep.models.length))) {
                mp.upsertEndpoint(ep);
                if (ep.sleep_provider && $("setSleepProvider") && Array.from($("setSleepProvider").options).some(function (o) { return o.value === ep.sleep_provider; })) {
                  $("setSleepProvider").value = ep.sleep_provider;
                  if (H.updateSleepProviderVisibility) H.updateSleepProviderVisibility(ep.sleep_provider);
                }
                if (ep.api_base && $("setSleepApiBase")) $("setSleepApiBase").value = ep.api_base;
                var chatModels = mp.filterModelsForRole(ep.models, "chat");
                if (H.setSleepDatalist) H.setSleepDatalist(chatModels.map(function (m) { return m.id; }));
                if (chatModels.length && $("setSleepModel") && !$("setSleepModel").value.trim()) {
                  $("setSleepModel").value = chatModels[0].id;
                }
                if (H.setSleepModelStatus) {
                  H.setSleepModelStatus(
                    "Detected " + (ep.label || ep.server_kind || "endpoint") + " [" + (ep.api_type || "openai_compatible") + "] · " + chatModels.length + " model(s).",
                    "ok"
                  );
                }
                if (state.activeDockTab === "settings") renderDockPopover("settings");
              } else {
                if (H.setSleepModelStatus) {
                  H.setSleepModelStatus("Probe failed: " + ((ep && ep.error) || "unreachable"), "err");
                }
              }
            }).catch(function (err) {
              bProbeD.disabled = false;
              bProbeD.textContent = "Probe";
              if (H.setSleepModelStatus) {
                H.setSleepModelStatus("Probe failed: " + (err && err.message ? err.message : String(err)), "err");
              }
            });
          };
          aWrap.appendChild(aInp);
          aWrap.appendChild(bProbeD);
          aRow.appendChild(aWrap);
          body.appendChild(aRow);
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

          if (mp) {
            var matchedEp = mp.findEndpointByUrl($("setSleepApiBase") ? $("setSleepApiBase").value.trim() : "");
            if (matchedEp && matchedEp.models && matchedEp.models.length) {
              var mpRow = document.createElement("div");
              mpRow.className = "set-row";
              mpRow.innerHTML = "<span>Pick Model</span>";
              var mSel = document.createElement("select");
              mp.populateModelSelectForRole(mSel, matchedEp.models, "chat", $("setSleepModel").value.trim(), "Pick model…");
              mSel.onchange = function () {
                if (!mSel.value) return;
                $("setSleepModel").value = mSel.value;
                mInp.value = mSel.value;
                if (H.patchStore) H.patchStore({ "sleep.model": mSel.value });
              };
              mpRow.appendChild(mSel);
              body.appendChild(mpRow);
            }
          }
        }

        var sBtns = document.createElement("div");
        sBtns.className = "dock-pill-grid";
        var bSv = mkEl("button", "btn btn-sm", "Save Sleep");
        bSv.dataset.tip = "Save Sleep/Dream LLM provider, model, and endpoint settings.";
        bSv.onclick = function () { if ($("btnSaveSleepModel")) $("btnSaveSleepModel").click(); };
        var bDef = mkEl("button", "btn btn-sm", "★ Save Default");
        bDef.dataset.tip = "Save this Sleep LLM and your full config as the persistent default template (~/.locira/defaults/config.toml).";
        bDef.onclick = function () { if ($("btnSaveSleepAsDefault")) $("btnSaveSleepAsDefault").click(); };
        var bTst = mkEl("button", "btn btn-sm", "Test LLM");
        bTst.dataset.tip = "Send a quick health check to verify the Sleep/Dream LLM responds.";
        bTst.onclick = function () { if ($("btnTestSleepModel")) $("btnTestSleepModel").click(); };
        var bFull = mkEl("button", "btn btn-sm btn-accent", "Open Full Settings \u2192");
        bFull.dataset.tip = "Open the complete Settings drawer (Graphics, Recall, Sleep LLM, Backup).";
        bFull.onclick = function () {
          openControlPanel("settings", "sleep");
        };
        sBtns.appendChild(bSv);
        sBtns.appendChild(bDef);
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
    if ($("btnRunCollisionAudit")) $("btnRunCollisionAudit").onclick = function () { triggerCollisionAudit("collisionAuditStatus", $("btnRunCollisionAudit")); };
    if ($("btnDreamLabAudit")) $("btnDreamLabAudit").onclick = function () { triggerCollisionAudit("dreamLabStatus", $("btnDreamLabAudit")); };
    if ($("btnRunDreamActive")) $("btnRunDreamActive").onclick = function () { runDreamActiveAction("dreamLabStatus", $("btnRunDreamActive")); };
    if ($("btnDreamAuditActive")) $("btnDreamAuditActive").onclick = function () { triggerCollisionAudit("dreamLabStatus", $("btnDreamAuditActive"), "active_brains"); };
    if ($("btnDreamChooseBrains")) $("btnDreamChooseBrains").onclick = function () { setUiMode(true); openControlPanel("brains", "list"); };
    if ($("btnDreamOpenProposals")) $("btnDreamOpenProposals").onclick = function () { openControlPanel("review", "proposals"); };
    if ($("btnLogRunDreamActive")) $("btnLogRunDreamActive").onclick = function () { runDreamActiveAction("sleepStatus", $("btnLogRunDreamActive")); };
    if ($("btnLogRunSleepCurrent")) $("btnLogRunSleepCurrent").onclick = function () {
      if ($("btnRunSleep")) $("btnRunSleep").click();
      if ($("sleepStatus")) $("sleepStatus").textContent = "Running Sleep consolidation on the currently viewed brain…";
    };
    if ($("btnLogRefreshSleep")) $("btnLogRefreshSleep").onclick = function () {
      if (H.startSleepLogPolling) H.startSleepLogPolling();
    };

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
    if (H.modelPicker && H.modelPicker.bindSleepPanelControls) {
      H.modelPicker.bindSleepPanelControls();
    }
  }

  window.addEventListener("DOMContentLoaded", boot);
})();
