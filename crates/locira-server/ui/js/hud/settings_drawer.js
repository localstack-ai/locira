(function () {
  "use strict";
  var H = (window.__lociraHud = window.__lociraHud || {});
  var FG = H.FG;
  var $ = H.$;
  var state = H.state;
  var SETTINGS_KEY = H.SETTINGS_KEY;
  var TRAINER_FORM_KEY = H.TRAINER_FORM_KEY;
  var RESEARCH_PROFILE_PRESETS = H.RESEARCH_PROFILE_PRESETS;
  var SLEEP_PRESETS = H.SLEEP_PRESETS;
  function closeDockPopover() { return H.closeDockPopover && H.closeDockPopover.apply(this, arguments); }
  function loadBrain() { return H.loadBrain && H.loadBrain.apply(this, arguments); }
  function loadDreamProposals() { return H.loadDreamProposals && H.loadDreamProposals.apply(this, arguments); }
  function loadDreamRuns() { return H.loadDreamRuns && H.loadDreamRuns.apply(this, arguments); }
  function loadTraces() { return H.loadTraces && H.loadTraces.apply(this, arguments); }
  function populateHermesProfileSelect() { return H.populateHermesProfileSelect && H.populateHermesProfileSelect.apply(this, arguments); }
  function refreshBrainsList() { return H.refreshBrainsList && H.refreshBrainsList.apply(this, arguments); }
  function refreshProjectsList() { return H.refreshProjectsList && H.refreshProjectsList.apply(this, arguments); }
  function removeCuriosityCard() { return H.removeCuriosityCard && H.removeCuriosityCard.apply(this, arguments); }
  function renderBrainsModal() { return H.renderBrainsModal && H.renderBrainsModal.apply(this, arguments); }
  function renderOpsDrawer() { return H.renderOpsDrawer && H.renderOpsDrawer.apply(this, arguments); }
  function resolveDreamBase() { return H.resolveDreamBase && H.resolveDreamBase.apply(this, arguments); }
  function setFiringStatus() { return H.setFiringStatus && H.setFiringStatus.apply(this, arguments); }
  function setOpsTabActive() { return H.setOpsTabActive && H.setOpsTabActive.apply(this, arguments); }
  function setSleepDatalist() { return H.setSleepDatalist && H.setSleepDatalist.apply(this, arguments); }
  function syncSettingsUI() { return H.syncSettingsUI && H.syncSettingsUI.apply(this, arguments); }
  function updateDreamActiveTargetsUi() { return H.updateDreamActiveTargetsUi && H.updateDreamActiveTargetsUi.apply(this, arguments); }
  function updateSleepProviderVisibility() { return H.updateSleepProviderVisibility && H.updateSleepProviderVisibility.apply(this, arguments); }
  function upsertCuriosityCard() { return H.upsertCuriosityCard && H.upsertCuriosityCard.apply(this, arguments); }
    function setSettingsTab(tab) {
      state.settingsTab = tab || "dream";
      var map = { viewer: "privacy", privacy: "privacy", dream: "dream", sleep: "sleep", recall: "recall", curiosity: "curiosity", harnesses: "harnesses", alerts: "alerts", system: "system" };
      var subKey = map[state.settingsTab] || "dream";
      state.panelSubtabs.settings = subKey;
      if (state.setPanelSubtab) state.setPanelSubtab("settings", subKey);
      else if (subKey === "harnesses" && renderHarnessesPanel) renderHarnessesPanel();
    }

    function setHelpTab() {
      // Quick Reference cards render inside the Help Guide sub-tab.
    }
    function openHelpModal() {
      if (typeof setUiMode === "function") setUiMode(true);
      if (state.openControlPanel) state.openControlPanel("brains", "help");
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

    if ($("btnSaveSleepAsDefault")) {
      $("btnSaveSleepAsDefault").onclick = function () {
        var base = resolveDreamBase();
        if (!base) {
          setSleepModelStatus("Demo mode — start live server to save defaults.", "err");
          return;
        }
        var patch = buildSleepPatch();
        setSleepModelStatus("Saving Sleep LLM & full config as default…", "info");
        FG.api.saveSettings(base, patch).then(function (res) {
          if (!res) {
            setSleepModelStatus("Save error — verify API connection.", "err");
            return null;
          }
          return FG.api.saveSettingsAsDefault(base);
        }).then(function (defRes) {
          if (!defRes || defRes.error) {
            if (defRes !== null) setSleepModelStatus("Failed to save default template.", "err");
            return;
          }
          state.hasSavedDefault = true;
          if ($("btnRestoreSavedDefault")) $("btnRestoreSavedDefault").classList.remove("hidden");
          setSleepModelStatus("Saved Sleep LLM & full config as default ✓", "ok");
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
          setSleepModelStatus("Demo mode — start live server to probe models.", "err");
          return;
        }
        var btn = $("btnFetchSleepModels");
        var ov = getSleepOverride();
        btn.disabled = true;
        btn.textContent = "Probing…";
        setSleepModelStatus("Probing endpoint API type & served models…", "info");
        var mp = H.modelPicker;
        if (mp && mp.probe && ov.api_base) {
          mp.probe(base, ov.api_base, ov.provider, ov.api_key).then(function (ep) {
            btn.disabled = false;
            btn.textContent = "Probe";
            if (ep && (ep.ok || (ep.models && ep.models.length))) {
              mp.upsertEndpoint(ep);
              if (ep.sleep_provider && $("setSleepProvider") && Array.from($("setSleepProvider").options).some(function (o) { return o.value === ep.sleep_provider; })) {
                $("setSleepProvider").value = ep.sleep_provider;
                updateSleepProviderVisibility(ep.sleep_provider);
              }
              if (ep.api_base && $("setSleepApiBase")) $("setSleepApiBase").value = ep.api_base;
              var chatModels = mp.filterModelsForRole(ep.models, "chat");
              setSleepDatalist(chatModels.map(function (m) { return m.id; }));
              mp.populateModelSelectForRole($("sleepModelSelect"), ep.models, "chat", $("setSleepModel") ? $("setSleepModel").value.trim() : "", "Pick model…");
              mp.updateApiBadge($("sleepApiTypeBadge"), ep);
              if (chatModels.length && $("setSleepModel") && !$("setSleepModel").value.trim()) {
                $("setSleepModel").value = chatModels[0].id;
              }
              setSleepModelStatus(
                "Detected " + ep.label + " [" + ep.api_type + "] · " + chatModels.length + " model(s).",
                "ok"
              );
              return;
            }
            if (ep && ep.api_type && ep.api_type !== "unknown") {
              mp.updateApiBadge($("sleepApiTypeBadge"), ep);
            }
            // Fallback to curated provider model list
            FG.api.fetchSleepModels(base, ov).then(function (r) {
              if (!r) {
                setSleepModelStatus("Probe failed: " + ((ep && ep.error) || "unreachable"), "err");
                return;
              }
              setSleepDatalist(r.models || []);
              mp.populateModelSelectForRole($("sleepModelSelect"), (r.models || []).map(function (id) { return { id: id, role: "chat" }; }), "chat", $("setSleepModel") ? $("setSleepModel").value.trim() : "", "Pick model…");
              setSleepModelStatus(
                r.ok
                  ? ("Fetched " + (r.models || []).length + " models (" + r.source + ")")
                  : ("Using curated presets (" + ((ep && ep.error) || r.error || "endpoint unreachable") + ")"),
                r.ok ? "ok" : "err"
              );
            });
          }).catch(function (err) {
            btn.disabled = false;
            btn.textContent = "Probe";
            setSleepModelStatus("Probe failed: " + (err && err.message ? err.message : String(err)), "err");
          });
          return;
        }
        FG.api.fetchSleepModels(base, ov).then(function (r) {
          btn.disabled = false;
          btn.textContent = "Probe";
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
          btn.textContent = "Probe";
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
        var ov = getSleepOverride();
        var mp = H.modelPicker;
        var runPromise = (mp && mp.test)
          ? mp.test(base, Object.assign({ role: "chat" }, ov))
          : FG.api.testSleepModel(base, ov);
        runPromise.then(function (r) {
          btn.disabled = false;
          btn.textContent = "Test LLM";
          if (!r) {
            setSleepModelStatus("Connection test failed (empty server response).", "err");
            return;
          }
          if (mp && mp.updateApiBadge && r.api_type) {
            mp.updateApiBadge($("sleepApiTypeBadge"), { ok: !!r.ok, server_kind: r.server_kind || r.provider, api_type: r.api_type, error: r.error });
          }
          if (mp && mp.formatTestResult) {
            var fmt = mp.formatTestResult(r);
            setSleepModelStatus(fmt.text, fmt.tone);
          } else if (r.ok) {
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
        if (activeKey === "runs") {
          loadDreamRuns();
          loadDreamProposals();
        }
      } else if (tabName === "settings") {
        state.settingsTab = activeKey;
        if (activeKey === "sleep" && H.modelPicker) {
          H.modelPicker.bindSleepPanelControls();
          if (!state.detectedAt && state.data && state.data.baseUrl) H.modelPicker.discover(state.data.baseUrl, [], false);
        } else if (activeKey === "harnesses") {
          if (renderHarnessesPanel) renderHarnessesPanel();
          if (H.modelPicker) H.modelPicker.mountHarnessModelControls();
        } else if (activeKey === "system" && H.modelPicker) {
          H.modelPicker.mountInferenceModelControls();
          if (!state.detectedAt && state.data && state.data.baseUrl) H.modelPicker.discover(state.data.baseUrl, [], false);
        }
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

  H.buildSleepPatch = buildSleepPatch;
  H.closeControlPanel = closeControlPanel;
  H.closeLogModal = closeLogModal;
  H.formatSleepSummary = formatSleepSummary;
  H.getSleepOverride = getSleepOverride;
  H.invokeCuriosityCycle = invokeCuriosityCycle;
  H.mountOpsInto = mountOpsInto;
  H.openControlPanel = openControlPanel;
  H.openHelpModal = openHelpModal;
  H.openLogModal = openLogModal;
  H.openLogPopout = openLogPopout;
  H.patchStore = patchStore;
  H.pollExpandedPokeLogs = pollExpandedPokeLogs;
  H.renderHarnessesPanel = renderHarnessesPanel;
  H.renderPanelSubtabs = renderPanelSubtabs;
  H.replayAfterSleep = replayAfterSleep;
  H.runAttentionTest = runAttentionTest;
  H.runSleepAllAction = runSleepAllAction;
  H.setCollisionEdgesOnly = setCollisionEdgesOnly;
  H.setHelpTab = setHelpTab;
  H.setLegendPinned = setLegendPinned;
  H.setPanelSubtab = setPanelSubtab;
  H.setPanelTab = setPanelTab;
  H.setSettingsTab = setSettingsTab;
  H.setSleepModelStatus = setSleepModelStatus;
  H.setUiMode = setUiMode;
  H.startSleepLogPolling = startSleepLogPolling;
  H.stopSleepLogPolling = stopSleepLogPolling;
})();
