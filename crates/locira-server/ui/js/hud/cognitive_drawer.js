(function () {
  "use strict";
  var H = (window.__lociraHud = window.__lociraHud || {});
  var FG = H.FG;
  var $ = H.$;
  var state = H.state;
  var SETTINGS_KEY = H.SETTINGS_KEY;
  function applyActiveLayers() { return H.applyActiveLayers && H.applyActiveLayers.apply(this, arguments); }
  function invokeCuriosityCycle() { return H.invokeCuriosityCycle && H.invokeCuriosityCycle.apply(this, arguments); }
  function loadBrain() { return H.loadBrain && H.loadBrain.apply(this, arguments); }
  function openLogModal() { return H.openLogModal && H.openLogModal.apply(this, arguments); }
  function openLogPopout() { return H.openLogPopout && H.openLogPopout.apply(this, arguments); }
  function pollExpandedPokeLogs() { return H.pollExpandedPokeLogs && H.pollExpandedPokeLogs.apply(this, arguments); }
  function refreshBrainsList() { return H.refreshBrainsList && H.refreshBrainsList.apply(this, arguments); }
  function refreshProjectsList() { return H.refreshProjectsList && H.refreshProjectsList.apply(this, arguments); }
  function setFiringStatus() { return H.setFiringStatus && H.setFiringStatus.apply(this, arguments); }
  function startSleepLogPolling() { return H.startSleepLogPolling && H.startSleepLogPolling.apply(this, arguments); }
  function stopSleepLogPolling() { return H.stopSleepLogPolling && H.stopSleepLogPolling.apply(this, arguments); }
  function switchBrain() { return H.switchBrain && H.switchBrain.apply(this, arguments); }
  function syncSettingsUI() { return H.syncSettingsUI && H.syncSettingsUI.apply(this, arguments); }
    function setOpsTabActive(tab) {
      if (state.opsPollTimer) { clearTimeout(state.opsPollTimer); state.opsPollTimer = null; }
      if (state.pokeLogTimer) { clearTimeout(state.pokeLogTimer); state.pokeLogTimer = null; }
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
          inp.placeholder = "e.g. Why do miso and brown butter pair so well?";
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
            card.appendChild(mkEl("div", "disc-body-scroll", d.content));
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
            var bDelDisc = mkEl("button", "btn btn-sm btn-danger", "🗑 Delete");
            bDelDisc.setAttribute("data-tip", "Delete Discovery|Moves this memory to Trash and removes it from the brain (with Undo).");
            bDelDisc.onclick = function () {
              if (H.deleteMemoryItem) {
                H.deleteMemoryItem({ id: d.id, uid: d.uid, title: d.title }, {
                  hard: false,
                  onDeleted: renderOpsDrawer,
                });
              }
            };
            acts.appendChild(bLove); acts.appendChild(bFlop); acts.appendChild(bDelDisc);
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
          if (!probs.length) {
            body.appendChild(mkEl("div", "ops-card-meta", "No Failure Memory (SIM) records logged yet. When an agent hits recurring tool or test failures, Locira tracks root causes, repair attempts, and verification rules here."));
            return;
          }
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

    function renderTrainerTab(base, body, st) {
      if (!state.trainer) {
        state.trainer = { preset: "offline_mastery", advMode: false, jobId: null, sse: null, lastStatus: null, pendingTopic: "" };
      }
      var tr = state.trainer;
      if (tr.sse) { try { tr.sse.close(); } catch (_) {} tr.sse = null; }
      body.innerHTML = "";

      function escHtml(s) {
        return String(s == null ? "" : s).replace(/[&<>"']/g, function (c) {
          return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c];
        });
      }

      var wrap = mkEl("div", "tr-panel");
      wrap.innerHTML =
        "<div class='tr-head'>" +
          "<span class='tr-badge'>100% Offline &middot; Zero Hollow Pointers</span>" +
          "<div class='tr-head-actions'>" +
            "<label class='tr-adv-toggle' data-tip='Advanced Mode|Show Docker + Pi Agent sandbox, websearch providers, M1-M10 methods, and raw console logs.'><input id='trHudAdvChk' type='checkbox' /><span>Advanced</span></label>" +
            "<button id='trHudRefreshBtn' type='button' class='btn btn-sm'>↻</button>" +
            "<a href='/trainer/' target='_blank' rel='noopener' class='btn btn-sm' style='text-decoration:none;'>↗ Full View</a>" +
          "</div>" +
        "</div>" +
        "<div id='trHudOfflineCard' class='ops-card hidden'>" +
          "<div class='ops-card-title'>Brain Trainer service offline</div>" +
          "<div class='ops-card-meta' id='trHudOfflineMsg'>Start <code>./trainer/run.sh</code> or click Retry to auto-launch.</div>" +
          "<div class='ops-card-actions' style='margin-top:6px;'><button id='trHudRetryBtn' type='button' class='btn btn-sm btn-accent'>Retry</button></div>" +
        "</div>" +
        "<div class='ops-card'>" +
          "<div class='tr-field'>" +
            "<label for='trHudTopic'>1. What should this brain learn?</label>" +
            "<input id='trHudTopic' type='text' placeholder='e.g., Ham Radio RF & Part 97, SQLite Concurrency, Organic Chemistry…' />" +
            "<div class='tr-chips'>" +
              "<button type='button' class='tr-chip' data-tr-topic='Python Asyncio & SQLite Concurrency'>Coding</button>" +
              "<button type='button' class='tr-chip' data-tr-topic='Number Theory & Modular Arithmetic'>Math</button>" +
              "<button type='button' class='tr-chip' data-tr-topic='Clinical Acid-Base & Pharmacology'>Medicine</button>" +
              "<button type='button' class='tr-chip' data-tr-topic='Classical Mechanics & Electromagnetism'>Physics</button>" +
              "<button type='button' class='tr-chip' data-tr-topic='Amateur Radio RF, Antennas & FCC Part 97'>Ham Radio</button>" +
            "</div>" +
          "</div>" +
          "<div class='tr-row2'>" +
            "<div class='tr-field'><label for='trHudLlmUrl'>2. LLM Endpoint</label><input id='trHudLlmUrl' type='text' placeholder='http://127.0.0.1:8000/v1' /></div>" +
            "<div class='tr-field'><label for='trHudModel'>Model</label><select id='trHudModel'><option value=''>Scanning…</option></select></div>" +
          "</div>" +
          "<div class='tr-field'>" +
            "<label>3. Training Style</label>" +
            "<div class='tr-seg-group' id='trHudPresetSeg'>" +
              "<button type='button' class='tr-seg-btn' data-preset='fast'><strong>Fast</strong><span>~40 · 2–4 min</span></button>" +
              "<button type='button' class='tr-seg-btn active' data-preset='offline_mastery'><strong>Offline Mastery</strong><span>M9 Recommended</span></button>" +
              "<button type='button' class='tr-seg-btn' data-preset='deep_research'><strong>Deep Research</strong><span>~180 · Sleep</span></button>" +
            "</div>" +
          "</div>" +
          "<div class='tr-field'>" +
            "<label for='trHudNotes'>Optional Local Notes (paste or drop .md/.txt)</label>" +
            "<textarea id='trHudNotes' rows='2' placeholder='Optional private notes, cheat sheets, or drag a .txt/.md file here…'></textarea>" +
          "</div>" +
          "<div id='trHudAdvBox' class='tr-adv-box hidden'>" +
            "<div class='tr-adv-section'>" +
              "<h4>Sandbox &amp; Agent</h4>" +
              "<label class='tr-sm'>Engine<select id='trHudEngine'><option value='local_isolated'>Local Isolated Sandbox (Instant)</option><option value='docker_pi'>Docker + Pi Coding Agent</option></select></label>" +
              "<div class='tr-row2'>" +
                "<label class='tr-sm'>RAM<input id='trHudDockerMem' type='text' value='2g' /></label>" +
                "<label class='tr-sm'>CPUs<input id='trHudDockerCpu' type='text' value='2' /></label>" +
              "</div>" +
              "<div style='display:flex;align-items:center;gap:8px;flex-wrap:wrap;'>" +
                "<button id='trHudBuildDockerBtn' type='button' class='btn btn-sm'>Build Docker Image</button>" +
                "<span id='trHudDockerStatus' class='tr-hint'></span>" +
              "</div>" +
            "</div>" +
            "<div class='tr-adv-section'>" +
              "<h4>Training-Time Websearch</h4>" +
              "<label class='tr-switch-row'><span>Allow Websearch during training</span><input id='trHudWebChk' type='checkbox' checked /></label>" +
              "<label class='tr-sm'>Provider<select id='trHudWsProv'>" +
                "<option value='duckduckgo'>Auto Free (Wikipedia / EuropePMC / arXiv / DDG)</option>" +
                "<option value='searxng'>SearXNG (Self-Hosted)</option>" +
                "<option value='brave'>Brave Search (API Key)</option>" +
                "<option value='tavily'>Tavily (API Key)</option>" +
                "<option value='exa'>Exa (API Key)</option>" +
              "</select></label>" +
              "<label class='tr-sm'>API Key / SearXNG URL<input id='trHudWsKey' type='password' placeholder='Optional for Auto Free' /></label>" +
              "<div class='tr-row2'>" +
                "<label class='tr-sm'>Max Queries<input id='trHudMaxQ' type='number' min='1' max='20' value='10' /></label>" +
                "<label class='tr-sm'>Pages / Query<input id='trHudMaxP' type='number' min='1' max='5' value='3' /></label>" +
              "</div>" +
            "</div>" +
            "<div class='tr-adv-section'>" +
              "<h4>Cognitive Memory Architecture</h4>" +
              "<label class='tr-sm'>Method<select id='trHudMethod'>" +
                "<option value='M9_scaled_error_driven_facts' selected>M9: Scaled Error-Driven Facts (Recommended)</option>" +
                "<option value='M10_web_researched_mastery'>M10: Internet-Trained → Offline Facts</option>" +
                "<option value='M8_comprehensive_offline_mastery'>M8: Comprehensive Offline Mastery</option>" +
                "<option value='M4_error_driven'>M4: Error-Driven Blind Spots</option>" +
                "<option value='M2_atomic_facts'>M2: Atomic Fact &amp; Formula Cards</option>" +
                "<option value='M7_curiosity_dream'>M7: Curiosity / Dream Self-Study</option>" +
                "<option value='M6_callosa_native_hybrid'>M6: Hook + DeepRef Hybrid</option>" +
                "<option value='M5_graph_sleep'>M5: Two-Tier Graph + Sleep</option>" +
                "<option value='M3_trap_playbook'>M3: Trap / Playbook (TRIGGER/FIX)</option>" +
                "<option value='M1_raw_chunks'>M1: Raw Chunks (Baseline)</option>" +
              "</select></label>" +
              "<div class='tr-row2'>" +
                "<label class='tr-sm'>Target Mems<input id='trHudTargetMems' type='number' min='6' max='500' value='120' /></label>" +
                "<label class='tr-sm'>Temperature<input id='trHudTemp' type='number' min='0' max='1' step='0.05' value='0.2' /></label>" +
              "</div>" +
              "<label class='tr-sm'>Custom Brain ID (optional)<input id='trHudBrainId' type='text' placeholder='auto-from-topic' /></label>" +
              "<label class='tr-switch-row'><span>Strict Anti-Pointer Rewriting</span><input id='trHudStrictPtr' type='checkbox' checked /></label>" +
              "<label class='tr-switch-row'><span>Link Hook → DeepRef Graph</span><input id='trHudLinks' type='checkbox' checked /></label>" +
              "<label class='tr-switch-row'><span>Run Locira Sleep Consolidation</span><input id='trHudSleep' type='checkbox' /></label>" +
            "</div>" +
          "</div>" +
          "<div class='tr-cta'>" +
            "<button id='trHudStartBtn' type='button' class='btn btn-sm btn-accent'>✦ Train Brain</button>" +
            "<button id='trHudStopBtn' type='button' class='btn btn-sm hidden'>■ Stop</button>" +
            "<span id='trHudHint' class='tr-hint'>Saves to <code>trainer/packs/</code> · Live brains stay untouched.</span>" +
          "</div>" +
        "</div>" +
        "<div id='trHudProgCard' class='ops-card hidden'>" +
          "<div class='tr-head'>" +
            "<div><div class='ops-card-title' id='trHudProgTitle'>Training…</div><div class='ops-card-meta' id='trHudProgLabel'>Initializing sandbox</div></div>" +
            "<span class='tr-pct' id='trHudProgPct'>0%</span>" +
          "</div>" +
          "<div class='tr-bar'><div class='tr-bar-fill' id='trHudProgFill' style='width:0%'></div></div>" +
          "<div class='tr-stepper' id='trHudStepper'>" +
            "<div class='tr-step' data-stage='sandbox'><b>1</b>Sandbox</div>" +
            "<div class='tr-step' data-stage='research'><b>2</b>Research</div>" +
            "<div class='tr-step' data-stage='distill'><b>3</b>Distill</div>" +
            "<div class='tr-step' data-stage='link_sleep'><b>4</b>Link/Sleep</div>" +
            "<div class='tr-step' data-stage='audit'><b>5</b>Audit</div>" +
            "<div class='tr-step' data-stage='export'><b>6</b>Export</div>" +
          "</div>" +
          "<div id='trHudResultBar' class='tr-result-bar hidden'>" +
            "<div id='trHudResultStats' style='font-size:11.5px;font-weight:600;'></div>" +
            "<div class='tr-lib-actions'>" +
              "<select id='trHudDoneMode' style='width:auto;padding:4px 7px;font-size:11px;'><option value='sub-brain'>Sub-Brain</option><option value='merge'>Merge</option></select>" +
              "<a id='trHudDownloadBtn' class='btn btn-sm' href='#' style='text-decoration:none;'>↓ .ctxpack</a>" +
              "<button id='trHudInstallDoneBtn' type='button' class='btn btn-sm btn-accent'>Install to Locira</button>" +
            "</div>" +
          "</div>" +
          "<div id='trHudMemStream' class='tr-mem-stream'></div>" +
          "<pre id='trHudConsole' class='tr-console hidden'></pre>" +
        "</div>" +
        "<div class='ops-card'>" +
          "<div class='tr-head' style='margin-bottom:6px;'>" +
            "<div><div class='ops-card-title'>Brains Library (<code>trainer/packs/</code>)</div><div class='ops-card-meta'>Download or install any pack live into 3D Brain.</div></div>" +
            "<div style='display:flex;gap:6px;align-items:center;'>" +
              "<select id='trHudLibMode' style='width:auto;padding:4px 7px;font-size:11px;'><option value='sub-brain'>Sub-Brain</option><option value='merge'>Merge</option></select>" +
              "<button id='trHudLibRefreshBtn' type='button' class='btn btn-sm'>↻</button>" +
            "</div>" +
          "</div>" +
          "<div id='trHudLibGrid' class='tr-lib-grid'><div class='ops-card-meta'>Loading library…</div></div>" +
        "</div>";
      body.appendChild(wrap);

      if (tr.pendingTopic && $("trHudTopic")) {
        $("trHudTopic").value = tr.pendingTopic;
        tr.pendingTopic = "";
      }

      var PRESET_DEFAULTS = {
        fast: { method: "M9_scaled_error_driven_facts", target: 40, q: 4, p: 2, links: true, sleep: false },
        offline_mastery: { method: "M9_scaled_error_driven_facts", target: 120, q: 10, p: 3, links: true, sleep: false },
        deep_research: { method: "M7_curiosity_dream", target: 180, q: 14, p: 3, links: true, sleep: true },
      };
      var STAGES = ["sandbox", "research", "distill", "link_sleep", "audit", "export"];
      var lastPackRel = "";

      function setAdv(on) {
        tr.advMode = !!on;
        try { localStorage.setItem("locira-trainer-adv", tr.advMode ? "1" : "0"); } catch (_) {}
        if ($("trHudAdvChk")) $("trHudAdvChk").checked = tr.advMode;
        if ($("trHudAdvBox")) $("trHudAdvBox").classList.toggle("hidden", !tr.advMode);
        if ($("trHudConsole")) $("trHudConsole").classList.toggle("hidden", !tr.advMode);
      }
      setAdv(tr.advMode);
      if ($("trHudAdvChk")) $("trHudAdvChk").onchange = function (e) { setAdv(e.target.checked); };

      wrap.querySelectorAll(".tr-chip").forEach(function (c) {
        c.onclick = function () { if ($("trHudTopic")) $("trHudTopic").value = c.getAttribute("data-tr-topic") || ""; };
      });
      wrap.querySelectorAll("#trHudPresetSeg .tr-seg-btn").forEach(function (btn) {
        btn.classList.toggle("active", btn.getAttribute("data-preset") === tr.preset);
        btn.onclick = function () {
          tr.preset = btn.getAttribute("data-preset") || "offline_mastery";
          wrap.querySelectorAll("#trHudPresetSeg .tr-seg-btn").forEach(function (x) { x.classList.toggle("active", x === btn); });
          var d = PRESET_DEFAULTS[tr.preset];
          if (d) {
            if ($("trHudMethod")) $("trHudMethod").value = d.method;
            if ($("trHudTargetMems")) $("trHudTargetMems").value = d.target;
            if ($("trHudMaxQ")) $("trHudMaxQ").value = d.q;
            if ($("trHudMaxP")) $("trHudMaxP").value = d.p;
            if ($("trHudLinks")) $("trHudLinks").checked = d.links;
            if ($("trHudSleep")) $("trHudSleep").checked = d.sleep;
          }
        };
      });

      var notesEl = $("trHudNotes");
      if (notesEl) {
        notesEl.ondragover = function (e) { e.preventDefault(); };
        notesEl.ondrop = function (e) {
          e.preventDefault();
          var f = e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files[0];
          if (!f) return;
          var reader = new FileReader();
          reader.onload = function () {
            notesEl.value += (notesEl.value ? "\n\n" : "") + reader.result;
            if (st) st.textContent = "Loaded " + f.name + " into Local Notes.";
          };
          reader.readAsText(f);
        };
      }

      function updateStepper(stage, pct, label) {
        if ($("trHudProgPct")) $("trHudProgPct").textContent = (pct || 0) + "%";
        if ($("trHudProgFill")) $("trHudProgFill").style.width = (pct || 0) + "%";
        if ($("trHudProgLabel")) $("trHudProgLabel").textContent = label || "";
        var idx = STAGES.indexOf(stage);
        wrap.querySelectorAll("#trHudStepper .tr-step").forEach(function (el) {
          var si = STAGES.indexOf(el.getAttribute("data-stage"));
          el.classList.toggle("done", si < idx || pct >= 100);
          el.classList.toggle("active", si === idx && pct < 100);
        });
      }

      function appendMem(m) {
        var box = $("trHudMemStream");
        if (!box) return;
        var card = document.createElement("div");
        card.className = "tr-mem-card";
        card.innerHTML =
          "<div class='tr-mem-card-head'><strong>" + escHtml(m.title || "Memory") + "</strong>" +
          "<span class='tr-mem-reg'>" + escHtml(m.brain_region || "neocortex") + "</span></div>" +
          "<div class='ops-card-meta'>" + escHtml((m.content || "").slice(0, 180)) + "</div>";
        box.prepend(card);
      }

      function installPack(relPath, mode, triggerBtn) {
        if (!relPath) return;
        if (triggerBtn) triggerBtn.disabled = true;
        if (st) st.textContent = "Installing pack (" + mode + ")…";
        FG.api.trainerInstallBrain(base, { path: relPath, mode: mode, trust_pack: true }).then(function (res) {
          if (triggerBtn) triggerBtn.disabled = false;
          if (!res || !res.ok) {
            if (st) st.textContent = "Install failed: " + ((res && (res.error || res.stderr)) || "unknown error");
            return;
          }
          if (st) {
            st.textContent = "Installed '" + (res.name || res.pack_id || relPath) + "': +" +
              (res.imported || 0) + " items (" + (res.reindexed || 0) + " embedded).";
          }
          refreshProjectsList().then(function () {
            if (res.project_uid && res.mode === "sub-brain") {
              var next = FG.api.getActiveLayers();
              if (next.indexOf(res.project_uid) === -1) next.push(res.project_uid);
              applyActiveLayers(next);
            } else {
              loadBrain(state.filters.priv);
            }
          });
        });
      }

      function subscribeJob(jobId) {
        if (tr.sse) { try { tr.sse.close(); } catch (_) {} tr.sse = null; }
        tr.jobId = jobId;
        var es = new EventSource(FG.api.trainerJobEventsUrl(base, jobId));
        tr.sse = es;
        es.onmessage = function (ev) {
          if (!document.body.contains(wrap)) { es.close(); return; }
          var msg;
          try { msg = JSON.parse(ev.data); } catch (_) { return; }
          var d = msg.data || {};
          if (msg.type === "snapshot") {
            if ($("trHudProgCard")) $("trHudProgCard").classList.remove("hidden");
            if ($("trHudProgTitle")) $("trHudProgTitle").textContent = "Training: " + (d.topic || d.brain_id || "");
            updateStepper(d.stage, d.pct, d.label);
            if ($("trHudConsole") && Array.isArray(d.logs_tail)) $("trHudConsole").textContent = d.logs_tail.join("\n");
            if ($("trHudStartBtn")) $("trHudStartBtn").disabled = d.status === "running";
            if ($("trHudStopBtn")) $("trHudStopBtn").classList.toggle("hidden", d.status !== "running");
          } else if (msg.type === "stage") {
            updateStepper(d.stage, d.pct, d.label);
          } else if (msg.type === "log") {
            var con = $("trHudConsole");
            if (con) { con.textContent += (con.textContent ? "\n" : "") + (d.msg || ""); con.scrollTop = con.scrollHeight; }
          } else if (msg.type === "memory") {
            appendMem(d);
          } else if (msg.type === "done") {
            if ($("trHudStopBtn")) $("trHudStopBtn").classList.add("hidden");
            if ($("trHudStartBtn")) $("trHudStartBtn").disabled = false;
            if ($("trHudProgTitle")) $("trHudProgTitle").textContent = "Ready: " + (d.brain_id || "brain") + ".ctxpack";
            if ($("trHudResultBar")) $("trHudResultBar").classList.remove("hidden");
            if ($("trHudResultStats")) {
              $("trHudResultStats").textContent =
                (d.items || 0) + " mems · " + (d.edges || 0) + " links · " +
                (d.avg_words || 0) + " avg w · " + ((d.pointer_rate || 0) * 100).toFixed(1) + "% ptr · " + (d.elapsed_s || 0) + "s";
            }
            lastPackRel = d.rel_path || "";
            if ($("trHudDownloadBtn")) $("trHudDownloadBtn").href = FG.api.trainerDownloadUrl(base, lastPackRel);
            if (st) st.textContent = "Brain '" + (d.brain_id || "brain") + "' exported to trainer/packs/.";
            loadLibrary();
            es.close();
          } else if (msg.type === "error" || msg.type === "cancelled") {
            if ($("trHudStopBtn")) $("trHudStopBtn").classList.add("hidden");
            if ($("trHudStartBtn")) $("trHudStartBtn").disabled = false;
            if ($("trHudProgTitle")) $("trHudProgTitle").textContent = msg.type === "error" ? ("Failed: " + (d.error || "")) : "Cancelled";
            if (st) st.textContent = msg.type === "error" ? ("Training failed: " + (d.error || "")) : "Training cancelled.";
            es.close();
          }
        };
      }

      function populateModels(serversList) {
        var sel = $("trHudModel");
        var urlInp = $("trHudLlmUrl");
        if (!sel) return;
        var seen = {};
        var options = [];
        (serversList || []).forEach(function (srv) {
          var ep = srv.base_url || srv.api_base || "";
          (srv.models || []).forEach(function (m) {
            var mid = typeof m === "string" ? m : (m && m.id);
            if (!mid) return;
            var key = ep + "::" + mid;
            if (seen[key]) return;
            seen[key] = true;
            options.push({ id: mid, url: ep });
          });
        });
        var prev = sel.value;
        sel.innerHTML = "";
        if (!options.length) {
          var empty = document.createElement("option");
          empty.value = "local"; empty.textContent = "local (enter endpoint)";
          sel.appendChild(empty);
          return;
        }
        options.forEach(function (o) {
          var opt = document.createElement("option");
          opt.value = o.id;
          opt.textContent = o.id;
          opt.setAttribute("data-url", o.url);
          sel.appendChild(opt);
        });
        if (prev && options.some(function (o) { return o.id === prev; })) sel.value = prev;
        if (urlInp && !urlInp.value && options[0].url) urlInp.value = options[0].url;
        sel.onchange = function () {
          var picked = sel.options[sel.selectedIndex];
          var u = picked && picked.getAttribute("data-url");
          if (u && urlInp) urlInp.value = u;
        };
      }

      function loadLibrary() {
        var box = $("trHudLibGrid");
        if (!box) return;
        FG.api.trainerBrains(base).then(function (d) {
          if (!document.body.contains(box)) return;
          var list = (d && d.brains) || [];
          if (!list.length) {
            box.innerHTML = "<div class='ops-card-meta'>No .ctxpack brains yet. Train one above!</div>";
            return;
          }
          box.innerHTML = list.map(function (b) {
            var meta = (b.items || 0) + " mems · " + (b.edges || 0) + " links" +
              (b.avg_words ? (" · " + b.avg_words + " avg w") : "") +
              (b.pointer_rate ? (" · " + (b.pointer_rate * 100).toFixed(1) + "% ptr") : "") +
              " · " + (b.size_kb || 0) + " KB";
            return (
              "<div class='tr-lib-card'>" +
                "<div class='tr-lib-head'><strong style='font-size:12px;word-break:break-word;'>" + escHtml(b.name || b.brain_id) + "</strong>" +
                "<span class='tr-mem-reg'>" + escHtml(b.method === "legacy-pack" ? "archive" : (b.group || "pack")) + "</span></div>" +
                "<div class='ops-card-meta'>" + escHtml(meta) + "</div>" +
                "<div class='tr-lib-actions'>" +
                  "<a class='btn btn-sm' style='text-decoration:none;' href='" + escHtml(FG.api.trainerDownloadUrl(base, b.rel_path)) + "'>↓ .ctxpack</a>" +
                  "<button type='button' class='btn btn-sm btn-accent tr-hud-inst-btn' data-path='" + escHtml(b.rel_path) + "'>Install</button>" +
                "</div>" +
              "</div>"
            );
          }).join("");
          box.querySelectorAll(".tr-hud-inst-btn").forEach(function (btn) {
            btn.onclick = function () {
              var mode = $("trHudLibMode") ? $("trHudLibMode").value : "sub-brain";
              installPack(btn.getAttribute("data-path"), mode, btn);
            };
          });
        });
      }

      function refreshAll() {
        if (st) st.textContent = "Checking Brain Trainer & local models…";
        Promise.all([
          FG.api.trainerStatus(base),
          FG.api.discoverLocalModels ? FG.api.discoverLocalModels(base, []) : Promise.resolve(null),
        ]).then(function (pair) {
          if (!document.body.contains(wrap)) return;
          var d = pair[0] || {};
          var disc = pair[1] || {};
          tr.lastStatus = d;
          var online = !!d.online;
          if ($("trHudOfflineCard")) $("trHudOfflineCard").classList.toggle("hidden", online);
          if ($("trHudOfflineMsg") && d.error) {
            $("trHudOfflineMsg").textContent = d.error + " — run ./trainer/run.sh or click Retry.";
          }
          if ($("trHudStartBtn")) $("trHudStartBtn").disabled = !online;
          var merged = [].concat(d.llm_servers || [], disc.endpoints || []);
          populateModels(merged);
          if ($("trHudDockerStatus") && d.docker_build && d.docker_build.status !== "idle") {
            $("trHudDockerStatus").textContent = "Image: " + d.docker_build.status;
          }
          if (online) {
            if (st) st.textContent = "Brain Trainer online · " + (d.library_count || 0) + " pack(s) in library.";
            loadLibrary();
            if (Array.isArray(d.active_jobs) && d.active_jobs.length && !tr.sse) {
              subscribeJob(d.active_jobs[0].id);
            }
          } else if (st) {
            st.textContent = "Brain Trainer offline.";
          }
        });
      }

      if ($("trHudRefreshBtn")) $("trHudRefreshBtn").onclick = refreshAll;
      if ($("trHudRetryBtn")) $("trHudRetryBtn").onclick = refreshAll;
      if ($("trHudLibRefreshBtn")) $("trHudLibRefreshBtn").onclick = loadLibrary;
      if ($("trHudBuildDockerBtn")) {
        $("trHudBuildDockerBtn").onclick = function () {
          FG.api.trainerBuildDocker(base).then(function (d) {
            if ($("trHudDockerStatus")) {
              $("trHudDockerStatus").textContent = (d && d.ok) ? "Building…" : ("Error: " + ((d && d.error) || "failed"));
            }
          });
        };
      }
      if ($("trHudInstallDoneBtn")) {
        $("trHudInstallDoneBtn").onclick = function () {
          var mode = $("trHudDoneMode") ? $("trHudDoneMode").value : "sub-brain";
          installPack(lastPackRel, mode, $("trHudInstallDoneBtn"));
        };
      }
      if ($("trHudStopBtn")) {
        $("trHudStopBtn").onclick = function () {
          if (tr.jobId) FG.api.trainerStopJob(base, tr.jobId);
        };
      }
      if ($("trHudStartBtn")) {
        $("trHudStartBtn").onclick = function () {
          var topic = ($("trHudTopic") && $("trHudTopic").value || "").trim();
          var llmUrl = ($("trHudLlmUrl") && $("trHudLlmUrl").value || "").trim();
          var llmModel = ($("trHudModel") && $("trHudModel").value || "").trim();
          if (!topic) { if (st) st.textContent = "Enter a topic first."; if ($("trHudTopic")) $("trHudTopic").focus(); return; }
          if (!llmUrl || !llmModel) { if (st) st.textContent = "Configure an LLM endpoint and model."; return; }
          if ($("trHudProgCard")) $("trHudProgCard").classList.remove("hidden");
          if ($("trHudResultBar")) $("trHudResultBar").classList.add("hidden");
          if ($("trHudMemStream")) $("trHudMemStream").innerHTML = "";
          if ($("trHudConsole")) $("trHudConsole").textContent = "";
          if ($("trHudProgTitle")) $("trHudProgTitle").textContent = "Training: " + topic;
          $("trHudStartBtn").disabled = true;
          if ($("trHudStopBtn")) $("trHudStopBtn").classList.remove("hidden");
          var wsProv = $("trHudWsProv") ? $("trHudWsProv").value : "duckduckgo";
          var wsKey = ($("trHudWsKey") && $("trHudWsKey").value || "").trim();
          FG.api.trainerStartJob(base, {
            topic: topic,
            brain_id: ($("trHudBrainId") && $("trHudBrainId").value || "").trim(),
            preset: tr.preset,
            llm_base_url: llmUrl,
            llm_model: llmModel,
            notes_text: ($("trHudNotes") && $("trHudNotes").value) || "",
            sandbox_engine: $("trHudEngine") ? $("trHudEngine").value : "local_isolated",
            docker_memory: ($("trHudDockerMem") && $("trHudDockerMem").value || "").trim() || "2g",
            docker_cpus: ($("trHudDockerCpu") && $("trHudDockerCpu").value || "").trim() || "2",
            enable_websearch: $("trHudWebChk") ? !!$("trHudWebChk").checked : true,
            websearch_provider: wsProv,
            websearch_api_key: wsKey,
            searxng_url: wsProv === "searxng" ? wsKey : "",
            max_search_queries: parseInt($("trHudMaxQ") && $("trHudMaxQ").value, 10) || 10,
            max_pages_per_query: parseInt($("trHudMaxP") && $("trHudMaxP").value, 10) || 3,
            method: $("trHudMethod") ? $("trHudMethod").value : "M9_scaled_error_driven_facts",
            target_memories: parseInt($("trHudTargetMems") && $("trHudTargetMems").value, 10) || 120,
            temperature: parseFloat($("trHudTemp") && $("trHudTemp").value) || 0.2,
            anti_pointer_strict: $("trHudStrictPtr") ? !!$("trHudStrictPtr").checked : true,
            enable_links: $("trHudLinks") ? !!$("trHudLinks").checked : true,
            enable_sleep: $("trHudSleep") ? !!$("trHudSleep").checked : false,
          }).then(function (d) {
            if (!d || !d.ok) {
              $("trHudStartBtn").disabled = false;
              if ($("trHudStopBtn")) $("trHudStopBtn").classList.add("hidden");
              if (st) st.textContent = "Start failed: " + ((d && d.error) || "unknown error");
              return;
            }
            if (st) st.textContent = "Training started for '" + topic + "'…";
            subscribeJob(d.job.id);
          });
        };
      }

      refreshAll();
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
        var pendingBanner = $("dreamLabPendingBanner");
        if (pendingBanner) {
          pendingBanner.classList.toggle("hidden", props.length === 0);
          if ($("dreamLabPendingText")) {
            $("dreamLabPendingText").textContent =
              "✦ " + props.length + " pending proposal(s) waiting for your review";
          }
        }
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
        var nowSec = Date.now() / 1000;
        runs.forEach(function (r) {
          var card = document.createElement("div");
          card.className = "ops-card";
          var ts = r.started_at ? new Date(r.started_at * 1000).toLocaleString() : "";
          var isStaleRunning = r.status === "running" && r.started_at && (nowSec - r.started_at > 3600);
          var pillText = r.status === "completed" ? "Completed"
            : (r.status === "rolled_back" ? "Rolled Back"
              : (isStaleRunning ? "Interrupted / Stale"
                : (r.status === "running" ? "Running" : (r.status || "Done"))));
          var pillClass = r.status === "completed" ? "is-ok"
            : (r.status === "rolled_back" ? "is-muted"
              : (isStaleRunning ? "is-warn" : "is-live"));
          var opsCnt = Number(r.ops_count || 0);
          var opsDesc = opsCnt > 0
            ? (opsCnt + " automatic edit(s) applied")
            : "Scanned · 0 automatic edits (protected items staged as Proposals)";
          var scopeLbl = r.store_target === "permanent" ? "Permanent Brain" : (r.store_target || "Brain");
          card.innerHTML =
            '<div class="dream-run-head">' +
              '<span class="ops-card-title">Run #' + r.id + " · " + String(scopeLbl).replace(/</g, "&lt;") + "</span>" +
              '<span class="dream-run-pill ' + pillClass + '">' + pillText + "</span>" +
            "</div>" +
            '<div class="ops-card-meta">' + opsDesc + "</div>" +
            '<div class="ops-card-meta">' + [String(r.model || "").replace(/</g, "&lt;"), ts].filter(Boolean).join(" · ") + "</div>";
          if (r.status !== "rolled_back") {
            var acts = document.createElement("div");
            acts.className = "ops-card-actions";
            var rb = document.createElement("button");
            rb.className = "btn btn-sm";
            rb.textContent = "Rollback Run";
            rb.setAttribute("data-tip", "Rollback Dream Run|Undoes automatic merges/edges from this run and dismisses its pending proposals.");
            rb.onclick = function () {
              var msg = isStaleRunning
                ? ("Roll back interrupted Run #" + r.id + " (" + scopeLbl + ")?\n\nThis marks the run as rolled back, restores any automatic edits it made, and dismisses pending proposals tied to it.")
                : ("Roll back Dream Run #" + r.id + " (" + scopeLbl + ")?\n\nThis restores any memories merged/archived by Run #" + r.id + " and rejects pending proposals from that run.");
              if (!window.confirm(msg)) return;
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

  H.loadDreamProposals = loadDreamProposals;
  H.loadDreamRuns = loadDreamRuns;
  H.mkEl = mkEl;
  H.renderOpsDrawer = renderOpsDrawer;
  H.renderTrainerTab = renderTrainerTab;
  H.resolveDreamBase = resolveDreamBase;
  H.runDreamActiveAction = runDreamActiveAction;
  H.setOpsTabActive = setOpsTabActive;
  H.triggerCollisionAudit = triggerCollisionAudit;
})();
