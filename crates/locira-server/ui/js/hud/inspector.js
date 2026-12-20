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
  function handleTelemetryEvent() { return H.handleTelemetryEvent && H.handleTelemetryEvent.apply(this, arguments); }
  function loadBrain() { return H.loadBrain && H.loadBrain.apply(this, arguments); }
  function openLogModal() { return H.openLogModal && H.openLogModal.apply(this, arguments); }
  function openLogPopout() { return H.openLogPopout && H.openLogPopout.apply(this, arguments); }
  function refreshProjectsList() { return H.refreshProjectsList && H.refreshProjectsList.apply(this, arguments); }
  function saveSettingsLocal() { return H.saveSettingsLocal && H.saveSettingsLocal.apply(this, arguments); }
  function scheduleIdleStatusReset() { return H.scheduleIdleStatusReset && H.scheduleIdleStatusReset.apply(this, arguments); }
  function setFiringStatus() { return H.setFiringStatus && H.setFiringStatus.apply(this, arguments); }
  function switchBrain() { return H.switchBrain && H.switchBrain.apply(this, arguments); }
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

  function deleteMemoryItem(item, opts) {
    opts = opts || {};
    if (!item) return Promise.resolve(false);
    var rawId = (item.id != null && item.id >= 1000000000) ? (item.id % 1000000000) : item.id;
    var deleteKey = (item.uid && String(item.uid).trim()) ? String(item.uid).trim() : (rawId != null ? String(rawId) : "");
    if (!deleteKey) return Promise.resolve(false);
    var hard = !!opts.hard;
    var label = (item.sensitivity === "secret") ? "this secret memory" : (item.title || ("Memory #" + deleteKey));
    var msg = hard
      ? ('Permanently erase "' + label + '"?\nThis cannot be undone.')
      : ('Delete memory "' + label + '"?\nIt will be removed from the brain immediately (you can Undo from the notification).');
    if (!window.confirm(msg)) return Promise.resolve(false);

    var base = (state.data && state.data.baseUrl) || (FG.api && FG.api.resolveBase ? FG.api.resolveBase() : "");
    if (!base) {
      // Demo mode: remove locally from state.data
      if (state.data) {
        var dropId = item.id;
        state.data.items = (state.data.items || []).filter(function (x) {
          if (item.uid && x.uid === item.uid) return false;
          return x.id !== dropId;
        });
        state.data.edges = (state.data.edges || []).filter(function (e) {
          return e.src !== dropId && e.dst !== dropId;
        });
        if (state.brain && state.brain.setData) {
          state.brain.setData(state.data, { preserveCamera: true });
        }
        applyFilters();
        updateStats();
      }
      renderPopup(null);
      setFiringStatus("Deleted: " + String(label).slice(0, 36), "active");
      scheduleIdleStatusReset(4000);
      if (typeof opts.onDeleted === "function") opts.onDeleted();
      return Promise.resolve(true);
    }

    return FG.api.deleteMemory(base, deleteKey, { hard: hard }).then(function (res) {
      if (!res || res.ok === false) {
        setFiringStatus("Delete failed: " + ((res && res.error) || "error"), "frozen");
        scheduleIdleStatusReset(5000);
        showEventNotification({
          badge: "⚠ Delete Failed",
          tone: "warn",
          title: label,
          summary: (res && res.error) || "Could not delete memory",
          detail: (res && res.error) || "Server rejected delete request.",
          hideDeleteAction: true,
        });
        return false;
      }
      renderPopup(null);
      setFiringStatus((hard ? "Erased: " : "Deleted: ") + String(label).slice(0, 36), "active");
      scheduleIdleStatusReset(4000);
      var reloadP = loadBrain(state.filters.priv, { preserveCamera: true }).then(function () {
        if ($("opsDrawer") && !$("opsDrawer").classList.contains("hidden") && state.refreshOpsDrawer) {
          state.refreshOpsDrawer();
        }
        if (typeof opts.onDeleted === "function") opts.onDeleted();
      });
      if (!hard) {
        showEventNotification({
          badge: "🗑 Memory Deleted",
          tone: "warn",
          title: label,
          summary: "Moved to Trash · removed from recall & 3D view",
          detail: "Click Undo Restore below to bring this memory back into your brain.",
          hideDeleteAction: true,
          customActionLabel: "↺ Undo Restore",
          onCustomAction: function (closeToast) {
            FG.api.restoreMemory(base, deleteKey).then(function (rr) {
              if (rr && rr.ok !== false) {
                if (typeof closeToast === "function") closeToast();
                setFiringStatus("Restored: " + String(label).slice(0, 36), "active");
                scheduleIdleStatusReset(4000);
                loadBrain(state.filters.priv, { preserveCamera: true }).then(function () {
                  if ($("opsDrawer") && !$("opsDrawer").classList.contains("hidden") && state.refreshOpsDrawer) {
                    state.refreshOpsDrawer();
                  }
                });
              }
            });
          },
        });
      }
      return reloadP.then(function () { return true; });
    });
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
          var relLabels = {
            contradicts: "Contradicts this memory",
            collides_at_limit: "Edge-case conflict at boundary limits",
            incompatible_parameterization: "Different scope / incompatible setup",
            caveat_for: "Important caveat to keep in mind",
          };
          var txt = document.createElement("span");
          txt.className = "pop-extra-val";
          txt.textContent = c.reason || relLabels[c.rel] || "Related caution link";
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
    if ($("popDeleteQuick")) {
      $("popDeleteQuick").onclick = function (e) {
        if (e) e.stopPropagation();
        deleteMemoryItem(it, { hard: false });
      };
    }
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

    var btnDelSoft = document.createElement("button");
    btnDelSoft.type = "button";
    btnDelSoft.className = "btn btn-danger";
    btnDelSoft.textContent = "🗑 Delete (Undoable)";
    btnDelSoft.setAttribute("data-tip", "Delete Memory (Undoable)|Moves this memory to Trash and removes it immediately from recall and the 3D brain (with Undo).");
    btnDelSoft.onclick = function () {
      deleteMemoryItem(it, { hard: false });
    };
    actBox.appendChild(btnDelSoft);

    var btnDelHard = document.createElement("button");
    btnDelHard.type = "button";
    btnDelHard.className = "btn btn-sm btn-danger";
    btnDelHard.textContent = "✕ Erase Permanently";
    btnDelHard.setAttribute("data-tip", "Erase Memory Permanently|Hard-deletes this memory, vectors, links, and cached thumbnails permanently.");
    btnDelHard.onclick = function () {
      deleteMemoryItem(it, { hard: true });
    };
    actBox.appendChild(btnDelHard);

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
    $("stItems").textContent = items.length;
    var stItemsBox = $("stItems") && $("stItems").closest ? $("stItems").closest(".stat-box") : null;
    if (stItemsBox) {
      if (st.items != null && st.items > items.length) {
        stItemsBox.setAttribute(
          "data-tip",
          "Loaded Memories|" + items.length + " visible in 3D · " + st.items + " total in database (" + (st.items - items.length) + " private/archived or beyond view cap)."
        );
      } else {
        stItemsBox.setAttribute(
          "data-tip",
          "Loaded Memories|Total active memory neurons currently loaded in the 3D brain view."
        );
      }
    }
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
      var wrap = document.createElement("div");
      wrap.className = "rt-mem-item-wrap";
      var btn = document.createElement("div");
      btn.setAttribute("role", "button");
      btn.setAttribute("tabindex", "0");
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
      btn.onkeydown = function (ev) {
        if (ev.key === "Enter" || ev.key === " ") {
          ev.preventDefault();
          btn.onclick();
        }
      };

      var delBtn = document.createElement("button");
      delBtn.type = "button";
      delBtn.className = "rt-mem-del";
      delBtn.title = "Delete Memory";
      delBtn.textContent = "🗑";
      delBtn.setAttribute("data-tip", "Delete Memory|Moves this memory to Trash and removes it from the brain (with Undo).");
      delBtn.onclick = function (ev) {
        ev.stopPropagation();
        deleteMemoryItem(it, { hard: false, onDeleted: renderRetraceMemories });
      };
      wrap.appendChild(btn);
      wrap.appendChild(delBtn);
      box.appendChild(wrap);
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
      right.textContent = [formatTraceTime(tr.created_at), Number(tr.total_ms || 0).toFixed(1) + " ms"].filter(Boolean).join(" · ");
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
      $("rtDetailMeta").textContent = [trace.intent, trace.source, Number(trace.total_ms || 0).toFixed(1) + " ms", interns].filter(Boolean).join(" · ");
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
    if (opts.itemId != null || opts.itemUid || opts.customActionLabel) {
      var actRow = document.createElement("div");
      actRow.style.cssText = "display:flex;gap:6px;flex-wrap:wrap;margin-top:2px;";
      if (opts.itemId != null || opts.itemUid) {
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

        if (!opts.hideDeleteAction) {
          var bDelToast = document.createElement("button");
          bDelToast.type = "button";
          bDelToast.className = "btn btn-sm btn-danger";
          bDelToast.textContent = "🗑 Delete";
          bDelToast.onclick = function (e) {
            e.stopPropagation();
            deleteMemoryItem({ id: opts.itemId, uid: opts.itemUid, title: opts.title }, {
              hard: false,
              onDeleted: removeCardNow,
            });
          };
          actRow.appendChild(bDelToast);
        }
      }
      if (opts.customActionLabel && typeof opts.onCustomAction === "function") {
        var bCustom = document.createElement("button");
        bCustom.type = "button";
        bCustom.className = "btn btn-sm btn-accent";
        bCustom.textContent = opts.customActionLabel;
        bCustom.onclick = function (e) {
          e.stopPropagation();
          opts.onCustomAction(removeCardNow);
        };
        actRow.appendChild(bCustom);
      }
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


  H.applyFilters = applyFilters;
  H.deleteMemoryItem = deleteMemoryItem;
  H.brainPartLabel = brainPartLabel;
  H.buildFallbackBriefText = buildFallbackBriefText;
  H.clearSearchFocusUI = clearSearchFocusUI;
  H.exitRetraceSession = exitRetraceSession;
  H.findNodeForEvent = findNodeForEvent;
  H.findTracesForMemory = findTracesForMemory;
  H.formatTraceTime = formatTraceTime;
  H.loadTraces = loadTraces;
  H.mediaBadgeForTrace = mediaBadgeForTrace;
  H.pollActiveCuriosityCards = pollActiveCuriosityCards;
  H.removeCuriosityCard = removeCuriosityCard;
  H.renderColorLegend = renderColorLegend;
  H.renderInternLegend = renderInternLegend;
  H.renderPopup = renderPopup;
  H.renderRetraceList = renderRetraceList;
  H.renderRetraceMemories = renderRetraceMemories;
  H.replayTraceOnBrain = replayTraceOnBrain;
  H.runDemoTrace = runDemoTrace;
  H.scheduleMemPopupAutoHide = scheduleMemPopupAutoHide;
  H.scheduleTopBriefAutoHide = scheduleTopBriefAutoHide;
  H.selectRetraceCall = selectRetraceCall;
  H.setMemPopupExpanded = setMemPopupExpanded;
  H.setRetraceDrawerView = setRetraceDrawerView;
  H.showEventNotification = showEventNotification;
  H.showTopRecallBrief = showTopRecallBrief;
  H.syncNavbarZoom = syncNavbarZoom;
  H.syncRetraceControls = syncRetraceControls;
  H.traceContainsMemory = traceContainsMemory;
  H.updateStats = updateStats;
  H.upsertCuriosityCard = upsertCuriosityCard;
  H.upsertTraceRecord = upsertTraceRecord;
})();
