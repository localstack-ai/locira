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
  function invokeCuriosityCycle() { return H.invokeCuriosityCycle && H.invokeCuriosityCycle.apply(this, arguments); }
  function loadBrain() { return H.loadBrain && H.loadBrain.apply(this, arguments); }
  function openLogModal() { return H.openLogModal && H.openLogModal.apply(this, arguments); }
  function openLogPopout() { return H.openLogPopout && H.openLogPopout.apply(this, arguments); }
  function pollExpandedPokeLogs() { return H.pollExpandedPokeLogs && H.pollExpandedPokeLogs.apply(this, arguments); }
  function refreshBrainsList() { return H.refreshBrainsList && H.refreshBrainsList.apply(this, arguments); }
  function refreshProjectsList() { return H.refreshProjectsList && H.refreshProjectsList.apply(this, arguments); }
  function setFiringStatus() { return H.setFiringStatus && H.setFiringStatus.apply(this, arguments); }
  function slugifyQuestionJs() { return H.slugifyQuestionJs && H.slugifyQuestionJs.apply(this, arguments); }
  function startSleepLogPolling() { return H.startSleepLogPolling && H.startSleepLogPolling.apply(this, arguments); }
  function stopSleepLogPolling() { return H.stopSleepLogPolling && H.stopSleepLogPolling.apply(this, arguments); }
  function switchBrain() { return H.switchBrain && H.switchBrain.apply(this, arguments); }
  function syncSettingsUI() { return H.syncSettingsUI && H.syncSettingsUI.apply(this, arguments); }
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
      var quickModelBar = document.createElement("div");
      quickModelBar.style.cssText = "display:flex;flex-direction:column;gap:5px;margin-top:6px;";
      var qmSummary = mkEl("span", "ops-card-meta", "Model: loading…");
      qmSummary.id = "trActiveModelSummary";
      qmSummary.style.cssText = "display:block;width:100%;overflow-wrap:anywhere;line-height:1.3;";
      var qmBtnRow = document.createElement("div");
      qmBtnRow.className = "model-probe-bar";
      qmBtnRow.style.margin = "0";
      var btnQuickDet = mkEl("button", "btn btn-sm", "⚡ Detect Local");
      btnQuickDet.id = "btnTrQuickDetect";
      var btnQuickTest = mkEl("button", "btn btn-sm", "Test Model");
      btnQuickTest.id = "btnTrQuickTest";
      var btnQuickDef = mkEl("button", "btn btn-sm", "★ Save Default");
      btnQuickDef.id = "btnTrQuickSaveDefault";
      btnQuickDef.setAttribute("data-tip", "Save Trainer Config as Default|Saves the current Trainer endpoint, model, and sampling config to ~/.locira/defaults/trainer.json.");
      qmBtnRow.appendChild(btnQuickDet);
      qmBtnRow.appendChild(btnQuickTest);
      qmBtnRow.appendChild(btnQuickDef);
      quickModelBar.appendChild(qmSummary);
      quickModelBar.appendChild(qmBtnRow);
      statusCard.appendChild(quickModelBar);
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
        "<div class='model-probe-bar'>" +
          "<button id='btnTrDetectModels' type='button' class='btn btn-sm btn-accent' data-tip='Auto-Detect Local Model Servers|Scans common local ports and identifies API types and served models.'>⚡ Detect Local</button>" +
          "<select id='trDetectedSelect'><option value=''>Click ⚡ Detect Local to scan…</option></select>" +
          "<span id='trApiTypeBadge' class='model-api-badge hidden'></span>" +
        "</div>" +
        "<div class='set-row' data-tip='Server Endpoint|OpenAI-compatible or Ollama API endpoint for Hermes and Sleep consolidation (e.g. http://127.0.0.1:8000/v1).'>" +
          "<span>API Endpoint</span>" +
          "<div class='set-wide-row'>" +
            "<input id='trEndpoint' type='text' placeholder='http://127.0.0.1:8000/v1' />" +
            "<button id='btnTrFetchModels' type='button' class='btn btn-sm'>Probe</button>" +
          "</div>" +
        "</div>" +
        "<div class='set-row' data-tip='Model Selector|Choose a detected/probed model or type any model ID served by your endpoint.'>" +
          "<span>Model</span>" +
          "<div class='set-wide-row'>" +
            "<input id='trModel' type='text' list='trModelList' placeholder='Qwen4-35B-A3B-Unbound' />" +
            "<datalist id='trModelList'></datalist>" +
            "<button id='btnTrTestModel' type='button' class='btn btn-sm'>Test Model</button>" +
          "</div>" +
        "</div>" +
        "<div class='set-row' data-tip='Available Endpoint Models|Quick dropdown populated from Detect Local or Probe.'>" +
          "<span>Served Models</span>" +
          "<select id='trModelSelect'><option value=''>Click Detect or Probe to load models…</option></select>" +
        "</div>" +
        "<div id='trModelTestStatus' class='model-status-line'></div>" +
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
        "</div>" +
        "<div class='set-btn-row' style='margin-top:8px;flex-wrap:wrap;'>" +
          "<button id='btnTrSaveDefaults' type='button' class='btn btn-sm btn-accent' data-tip='Save Trainer Defaults|Persists this endpoint, model, style, sampling, cadence, and schedule as server-side defaults (~/.locira/defaults/trainer.json).'>★ Save Trainer Config as Default</button>" +
          "<button id='btnTrLoadDefaults' type='button' class='btn btn-sm' data-tip='Load Saved Defaults|Reloads your saved server-side Trainer defaults into this form.'>↺ Load Saved Default</button>" +
          "<button id='btnTrResetDefaults' type='button' class='btn btn-sm' data-tip='Reset Trainer Defaults|Deletes saved Trainer defaults and restores built-in values.'>↺ Reset Trainer Defaults</button>" +
        "</div>" +
        "<div id='trDefaultsStatus' class='set-status' style='margin-top:4px;'></div>";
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

      var trPicker = null;
      function fetchTrainerModels(quiet) {
        readDomToForm();
        var mp = H.modelPicker;
        if (!quiet && st) st.textContent = "Probing " + tf.endpoint + "…";
        if (trPicker && !quiet) trPicker.setStatus("Probing endpoint API type & served models…", "info");
        var probePromise = (mp && mp.probe)
          ? mp.probe(base, tf.endpoint, "auto")
          : FG.api.trainerFetchModels(base, tf.endpoint);
        probePromise.then(function (r) {
          var modelIds = [];
          if (r && Array.isArray(r.models)) {
            modelIds = r.models.map(function (m) { return typeof m === "string" ? m : (m && m.id); }).filter(Boolean);
          }
          if (r && r.ok) {
            if (mp && mp.upsertEndpoint && r.api_type) mp.upsertEndpoint(r);
            if (trPicker && trPicker.updateBadge && r.api_type) trPicker.updateBadge(r);
            if (r.api_base && $("trEndpoint") && r.api_base !== tf.endpoint) {
              tf.endpoint = r.api_base;
              $("trEndpoint").value = r.api_base;
              saveTrainerForm();
            }
            populateModelSelect(modelIds);
            if (modelIds.length && (!tf.model || !modelIds.includes(tf.model))) {
              if (!tf.model) {
                tf.model = modelIds[0];
                if ($("trModel")) $("trModel").value = modelIds[0];
                saveTrainerForm();
              }
            }
            if (trPicker) {
              trPicker.refreshSummary();
              if (!quiet) {
                trPicker.setStatus(
                  "Detected " + (r.label || r.server_kind || "endpoint") + " [" + (r.api_type || "openai_compatible") + "] · " + modelIds.length + " model(s).",
                  "ok"
                );
              }
            }
            if (!quiet && st) st.textContent = "Probed " + modelIds.length + " model(s) [" + (r.api_type || "ok") + "].";
          } else {
            if (trPicker && trPicker.updateBadge && r && r.api_type) trPicker.updateBadge(r);
            if (trPicker && !quiet) trPicker.setStatus("Probe failed: " + ((r && r.error) || "unreachable"), "err");
            if (!quiet && st) st.textContent = "Model probe error: " + ((r && r.error) || "unreachable");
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
      function buildTrainerDefaultsPayload() {
        readDomToForm();
        return {
          endpoint: tf.endpoint || "http://127.0.0.1:8000/v1",
          model: tf.model || "",
          reasoning: tf.reasoning || "max",
          research_profile: tf.researchProfile || "auto",
          curiosity_depth: tf.curiosityDepth || "auto",
          temperature: parseOptNum(tf.temperature),
          top_p: parseOptNum(tf.topP),
          top_k: parseOptInt(tf.topK),
          sleep_temperature: parseOptNum(tf.sleepTemperature),
          study_minutes: tf.studyMinutes != null ? tf.studyMinutes : 10,
          max_turns: tf.maxTurns != null ? tf.maxTurns : 40,
          cooldown_secs: tf.cooldownSecs != null ? tf.cooldownSecs : 15,
          max_cycles: tf.maxCycles != null ? tf.maxCycles : 0,
          schedule: tf.schedule || "",
          plug_mode: tf.plugMode || "sub-brain",
          auto_plug: !!tf.autoPlug,
        };
      }
      function applyServerTrainerDefaults(defs) {
        if (!defs || typeof defs !== "object") return;
        if (defs.endpoint != null) tf.endpoint = String(defs.endpoint);
        if (defs.model != null) tf.model = String(defs.model);
        if (defs.reasoning != null) tf.reasoning = String(defs.reasoning);
        if (defs.research_profile != null) tf.researchProfile = String(defs.research_profile);
        if (defs.curiosity_depth != null) tf.curiosityDepth = String(defs.curiosity_depth);
        if ("temperature" in defs) tf.temperature = defs.temperature == null ? "" : String(defs.temperature);
        if ("top_p" in defs) tf.topP = defs.top_p == null ? "" : String(defs.top_p);
        if ("top_k" in defs) tf.topK = defs.top_k == null ? "" : String(defs.top_k);
        if ("sleep_temperature" in defs) tf.sleepTemperature = defs.sleep_temperature == null ? "" : String(defs.sleep_temperature);
        if (defs.study_minutes != null) tf.studyMinutes = Number(defs.study_minutes);
        if (defs.max_turns != null) tf.maxTurns = Number(defs.max_turns);
        if (defs.cooldown_secs != null) tf.cooldownSecs = Number(defs.cooldown_secs);
        if (defs.max_cycles != null) tf.maxCycles = Number(defs.max_cycles);
        if (defs.schedule != null) tf.schedule = String(defs.schedule);
        if (defs.plug_mode != null) tf.plugMode = String(defs.plug_mode);
        if (defs.auto_plug != null) tf.autoPlug = !!defs.auto_plug;
        syncFormToDom();
        saveTrainerForm();
        state.trainerFormHadLocal = true;
        if (trPicker && trPicker.refreshSummary) trPicker.refreshSummary();
      }
      function handleSaveTrainerDefaults() {
        var ds = $("trDefaultsStatus");
        var payload = buildTrainerDefaultsPayload();
        if (ds) ds.textContent = "Saving Trainer defaults…";
        FG.api.trainerSaveDefaults(base, payload).then(function (r) {
          if (!r || !r.ok) {
            var errMsg = "Failed to save Trainer defaults: " + ((r && r.error) || "unknown error");
            if (ds) ds.textContent = errMsg;
            if (st) st.textContent = errMsg;
            return;
          }
          state.trainerFormHadLocal = true;
          var okMsg = "Saved Trainer defaults to ~/.locira/defaults/trainer.json ✓";
          if (ds) ds.textContent = okMsg;
          if (st) st.textContent = okMsg;
        });
      }
      if ($("btnTrQuickSaveDefault")) $("btnTrQuickSaveDefault").onclick = handleSaveTrainerDefaults;
      if ($("btnTrSaveDefaults")) $("btnTrSaveDefaults").onclick = handleSaveTrainerDefaults;
      if ($("btnTrLoadDefaults")) {
        $("btnTrLoadDefaults").onclick = function () {
          var ds = $("trDefaultsStatus");
          if (ds) ds.textContent = "Loading saved Trainer defaults…";
          FG.api.trainerGetDefaults(base).then(function (r) {
            if (!r || !r.ok || !r.defaults) {
              if (ds) ds.textContent = "Failed to load Trainer defaults.";
              return;
            }
            applyServerTrainerDefaults(r.defaults);
            var msg = r.has_saved_defaults
              ? "Loaded saved Trainer defaults from ~/.locira/defaults/trainer.json ✓"
              : "No saved Trainer defaults yet — loaded built-in/Sleep defaults.";
            if (ds) ds.textContent = msg;
            if (st) st.textContent = msg;
          });
        };
      }
      if ($("btnTrResetDefaults")) {
        $("btnTrResetDefaults").onclick = function () {
          var ds = $("trDefaultsStatus");
          if (!window.confirm("Delete saved Trainer defaults (~/.locira/defaults/trainer.json) and restore built-in defaults?")) return;
          if (ds) ds.textContent = "Resetting Trainer defaults…";
          FG.api.trainerResetDefaults(base).then(function (r) {
            if (!r || !r.ok) {
              if (ds) ds.textContent = "Failed to reset Trainer defaults.";
              return;
            }
            try { localStorage.removeItem(TRAINER_FORM_KEY); } catch (_) {}
            if (r.defaults) applyServerTrainerDefaults(r.defaults);
            var msg = "Trainer defaults reset ✓";
            if (ds) ds.textContent = msg;
            if (st) st.textContent = msg;
          });
        };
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

        if (!state.trainerServerDefaultsApplied && statusRes && statusRes.defaults) {
          state.trainerServerDefaultsApplied = true;
          if (!state.trainerFormHadLocal) {
            applyServerTrainerDefaults(statusRes.defaults);
          }
        }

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
            $("trStatsMeta").textContent = "Not trained yet — click '▶ Start' to initialize '" + curSlug + "'." + presetTxt;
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
      if (H.modelPicker && H.modelPicker.mountTrainerModelControls) {
        trPicker = H.modelPicker.mountTrainerModelControls({
          base: base,
          getEndpoint: function () { return ($("trEndpoint") ? $("trEndpoint").value.trim() : tf.endpoint) || ""; },
          getModel: function () { return ($("trModel") ? $("trModel").value.trim() : tf.model) || ""; },
          applyServer: function (epBase, modelIds) {
            tf.endpoint = epBase;
            if ($("trEndpoint")) $("trEndpoint").value = epBase;
            populateModelSelect(modelIds || []);
            if (modelIds && modelIds.length) {
              tf.model = modelIds[0];
              if ($("trModel")) $("trModel").value = modelIds[0];
              if ($("trModelSelect")) $("trModelSelect").value = modelIds[0];
            }
            saveTrainerForm();
          },
          onStatus: function (msg) { if (st) st.textContent = msg; },
        });
      }
      refreshPullBrainOptions();
      fetchTrainerModels(true);
      pollTrainerOnce();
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

  H.activeTrainerTopic = activeTrainerTopic;
  H.loadDreamProposals = loadDreamProposals;
  H.loadDreamRuns = loadDreamRuns;
  H.mkEl = mkEl;
  H.renderOpsDrawer = renderOpsDrawer;
  H.renderTrainerTab = renderTrainerTab;
  H.resolveDreamBase = resolveDreamBase;
  H.runDreamActiveAction = runDreamActiveAction;
  H.saveTrainerForm = saveTrainerForm;
  H.setOpsTabActive = setOpsTabActive;
  H.triggerCollisionAudit = triggerCollisionAudit;
})();
