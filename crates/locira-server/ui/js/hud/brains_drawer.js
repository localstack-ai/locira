(function () {
  "use strict";
  var H = (window.__lociraHud = window.__lociraHud || {});
  var FG = H.FG;
  var $ = H.$;
  var state = H.state;
  var SETTINGS_KEY = H.SETTINGS_KEY;
  var TRAINER_FORM_KEY = H.TRAINER_FORM_KEY;
  var RESEARCH_PROFILE_PRESETS = H.RESEARCH_PROFILE_PRESETS;
  function exitRetraceSession() { return H.exitRetraceSession && H.exitRetraceSession.apply(this, arguments); }
  function formatSleepSummary() { return H.formatSleepSummary && H.formatSleepSummary.apply(this, arguments); }
  function loadBrain() { return H.loadBrain && H.loadBrain.apply(this, arguments); }
  function mkEl() { return H.mkEl && H.mkEl.apply(this, arguments); }
  function openControlPanel() { return H.openControlPanel && H.openControlPanel.apply(this, arguments); }
  function populateHermesProfileSelect() { return H.populateHermesProfileSelect && H.populateHermesProfileSelect.apply(this, arguments); }
  function renderOpsDrawer() { return H.renderOpsDrawer && H.renderOpsDrawer.apply(this, arguments); }
  function renderPopup() { return H.renderPopup && H.renderPopup.apply(this, arguments); }
  function replayAfterSleep() { return H.replayAfterSleep && H.replayAfterSleep.apply(this, arguments); }
  function runSleepAllAction() { return H.runSleepAllAction && H.runSleepAllAction.apply(this, arguments); }
  function setUiMode() { return H.setUiMode && H.setUiMode.apply(this, arguments); }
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
        card.appendChild(acts);

        var moreDet = document.createElement("details");
        moreDet.className = "brain-more-tools";
        if (state.editingBrainId === b.id || state.renamingModalKey === "brain:" + b.id) {
          moreDet.open = true;
        }
        var moreSum = document.createElement("summary");
        moreSum.textContent = "More tools ▾";
        moreDet.appendChild(moreSum);
        var moreActs = document.createElement("div");
        moreActs.className = "brain-card-actions";

        var bAssign = document.createElement("button");
        bAssign.className = "btn btn-sm";
        bAssign.textContent = "Connect Agents";
        bAssign.setAttribute("data-tip", "Connect Hermes Profiles|Choose which Hermes profiles read from and write to this brain.");
        bAssign.onclick = function () {
          state.editingBrainId = state.editingBrainId === b.id ? null : b.id;
          renderBrainsModal();
        };
        moreActs.appendChild(bAssign);

        var bRenameBrain = document.createElement("button");
        bRenameBrain.className = "btn btn-sm";
        bRenameBrain.textContent = "Rename";
        bRenameBrain.setAttribute("data-tip", "Rename Brain|Updates this brain's display name.");
        bRenameBrain.onclick = function () {
          var rKey = "brain:" + b.id;
          state.renamingModalKey = state.renamingModalKey === rKey ? null : rKey;
          renderBrainsModal();
        };
        moreActs.appendChild(bRenameBrain);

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
          moreActs.appendChild(bGuard);

          var bScan = document.createElement("button");
          bScan.className = "btn btn-sm";
          bScan.textContent = "Clean Noise";
          bScan.setAttribute("data-tip", "Scan & Clean System Noise|Scans this brain for leaked host OS, GPU, test-probe, or harness meta items and lets you remove them.");
          bScan.onclick = function () { runNoiseCleanAction(b, statusEl); };
          moreActs.appendChild(bScan);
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
        moreActs.appendChild(bEnv);

        if (b.id !== "core" && !b.trainer_slug) {
          var bUnreg = document.createElement("button");
          bUnreg.className = "btn btn-sm";
          bUnreg.textContent = "Unregister";
          bUnreg.setAttribute("data-tip", "Unregister Brain|Hides this brain from the registry switcher while keeping its database files intact on disk.");
          bUnreg.onclick = function () { confirmDeleteBrainAction(b, false, statusEl); };
          moreActs.appendChild(bUnreg);

          var bDelPerm = document.createElement("button");
          bDelPerm.className = "btn btn-sm btn-danger";
          bDelPerm.textContent = "Delete";
          bDelPerm.setAttribute("data-tip", "Delete Brain Permanently|Removes this brain from the registry AND permanently deletes its folder and SQLite database on disk.");
          bDelPerm.onclick = function () { confirmDeleteBrainAction(b, true, statusEl); };
          moreActs.appendChild(bDelPerm);
        }
        moreDet.appendChild(moreActs);
        card.appendChild(moreDet);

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


  H.applyActiveLayers = applyActiveLayers;
  H.confirmDeleteBrainAction = confirmDeleteBrainAction;
  H.getSelectedLayerNames = getSelectedLayerNames;
  H.isBrainActiveEntry = isBrainActiveEntry;
  H.refreshBrainsList = refreshBrainsList;
  H.refreshProjectsList = refreshProjectsList;
  H.renderBrainLayersMenu = renderBrainLayersMenu;
  H.renderBrainsModal = renderBrainsModal;
  H.renderMergeBrainsPane = renderMergeBrainsPane;
  H.renderProfileCheckboxes = renderProfileCheckboxes;
  H.runNoiseCleanAction = runNoiseCleanAction;
  H.switchBrain = switchBrain;
  H.switchProject = switchProject;
  H.toggleBrainActiveAction = toggleBrainActiveAction;
  H.updateBrainLayersLabel = updateBrainLayersLabel;
  H.updateDreamActiveTargetsUi = updateDreamActiveTargetsUi;
  H.updateSelectedSleepButtonLabel = updateSelectedSleepButtonLabel;
  H.updateTopInfoBar = updateTopInfoBar;
})();
