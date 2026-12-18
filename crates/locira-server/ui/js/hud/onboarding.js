/* Unified First-Run Onboarding & 22-Agent Setup Modal for Locira 3D Living Brain HUD. */
(function () {
  "use strict";
  var H = (window.__lociraHud = window.__lociraHud || {});
  var DISMISS_KEY = "locira-onboarding-dismissed-v1";

  function baseUrl() {
    var st = H.state || {};
    return (st.data && st.data.baseUrl)
      || (window.location && /^https?:/.test(window.location.origin) ? window.location.origin : "");
  }

  function apiJson(url, opts) {
    return fetch(url, opts).then(function (r) {
      return r.json().catch(function () { return {}; });
    });
  }

  function ensureStyles() {
    if (document.getElementById("lociraSetupStyles")) return;
    var css = document.createElement("style");
    css.id = "lociraSetupStyles";
    css.textContent = [
      "#lociraSetupModal{position:fixed;inset:0;z-index:9990;display:flex;align-items:center;justify-content:center;background:rgba(4,9,20,0.78);backdrop-filter:blur(8px);}",
      "#lociraSetupModal.hidden{display:none!important;}",
      ".lsm-card{width:min(820px,94vw);max-height:86vh;overflow:auto;background:rgba(13,20,38,0.96);border:1px solid rgba(56,189,248,0.3);border-radius:14px;padding:20px 24px;color:#e2e8f0;font-family:inherit;box-shadow:0 24px 60px rgba(0,0,0,0.6);}",
      ".lsm-head{display:flex;justify-content:space-between;align-items:center;gap:12px;margin-bottom:12px;}",
      ".lsm-head h2{margin:0;font-size:18px;color:#f8fafc;}",
      ".lsm-sub{font-size:12px;color:#94a3b8;margin-bottom:14px;}",
      ".lsm-grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(220px,1fr));gap:10px;margin-bottom:16px;}",
      ".lsm-prof{border:1px solid rgba(148,163,184,0.22);border-radius:10px;padding:10px 12px;background:rgba(15,23,42,0.75);cursor:pointer;text-align:left;color:inherit;}",
      ".lsm-prof.active{border-color:#38bdf8;background:rgba(56,189,248,0.12);}",
      ".lsm-agents{display:grid;grid-template-columns:repeat(auto-fill,minmax(230px,1fr));gap:8px;max-height:280px;overflow:auto;padding:4px 0;margin-bottom:14px;}",
      ".lsm-agent{border:1px solid rgba(148,163,184,0.18);border-radius:8px;padding:8px 10px;background:rgba(15,23,42,0.6);display:flex;flex-direction:column;gap:6px;font-size:12px;}",
      ".lsm-agent-row{display:flex;justify-content:space-between;align-items:center;gap:6px;}",
      ".lsm-badge{font-size:10px;padding:2px 6px;border-radius:999px;background:rgba(148,163,184,0.16);}",
      ".lsm-badge.ok{background:rgba(16,185,129,0.22);color:#6ee7b7;}",
      ".lsm-badge.det{background:rgba(56,189,248,0.22);color:#7dd3fc;}",
      ".lsm-foot{display:flex;justify-content:space-between;align-items:center;gap:10px;flex-wrap:wrap;border-top:1px solid rgba(148,163,184,0.16);padding-top:12px;}"
    ].join("");
    document.head.appendChild(css);
  }

  function renderModal() {
    ensureStyles();
    var modal = document.getElementById("lociraSetupModal");
    if (!modal) {
      modal = document.createElement("div");
      modal.id = "lociraSetupModal";
      modal.className = "hidden";
      modal.innerHTML =
        '<div class="lsm-card">' +
          '<div class="lsm-head">' +
            '<h2>Locira Setup &amp; Coding Agents</h2>' +
            '<button id="lsmClose" type="button" class="btn btn-sm">✕ Close</button>' +
          '</div>' +
          '<div id="lsmHwSummary" class="lsm-sub">Probing hardware &amp; coding agents…</div>' +
          '<div id="lsmProfiles" class="lsm-grid"></div>' +
          '<div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:6px;">' +
            '<strong style="font-size:13px;">AI Agent Integrations (22 Built-in + Custom)</strong>' +
            '<button id="lsmApplyDetected" type="button" class="btn btn-sm btn-accent">Auto-Configure All Detected</button>' +
          '</div>' +
          '<div id="lsmAgents" class="lsm-agents"></div>' +
          '<div class="lsm-foot">' +
            '<span id="lsmStatus" style="font-size:12px;color:#94a3b8;">Ready</span>' +
            '<div style="display:flex;gap:8px;">' +
              '<button id="lsmTestAll" type="button" class="btn btn-sm">Verify Installed</button>' +
              '<button id="lsmDone" type="button" class="btn btn-sm btn-accent">Save &amp; Continue</button>' +
            '</div>' +
          '</div>' +
        '</div>';
      document.body.appendChild(modal);

      var closeFn = function () {
        modal.classList.add("hidden");
        try { localStorage.setItem(DISMISS_KEY, "1"); } catch (_) {}
      };
      document.getElementById("lsmClose").onclick = closeFn;
      document.getElementById("lsmDone").onclick = closeFn;
    }
    return modal;
  }

  var selectedProfile = "standard";

  function refreshModalData() {
    var base = baseUrl();
    if (!base) return;
    var hwEl = document.getElementById("lsmHwSummary");
    var profEl = document.getElementById("lsmProfiles");
    var agEl = document.getElementById("lsmAgents");
    var stEl = document.getElementById("lsmStatus");

    Promise.all([
      apiJson(base + "/v1/setup/hardware"),
      apiJson(base + "/v1/setup/status"),
      apiJson(base + "/v1/agents"),
    ]).then(function (parts) {
      var hw = parts[0] || {};
      var status = parts[1] || {};
      var ag = parts[2] || {};
      var rec = hw.recommendation || {};
      selectedProfile = status.profile || rec.recommended_profile || "standard";

      if (hwEl) {
        hwEl.textContent =
          "Hardware: " + (rec.cpu_cores || "?") + " cores · " + (rec.total_ram_gb || "?") +
          " GiB RAM · " + (rec.free_disk_gb || "?") + " GiB free disk — Recommended: " +
          (rec.recommended_profile || "standard") + " (" + (rec.reason || "") + ")";
      }

      if (profEl && Array.isArray(hw.profiles)) {
        profEl.innerHTML = "";
        hw.profiles.forEach(function (p) {
          var btn = document.createElement("button");
          btn.type = "button";
          btn.className = "lsm-prof" + (p.name === selectedProfile ? " active" : "");
          btn.innerHTML =
            '<div style="display:flex;justify-content:space-between;align-items:center;"><strong>' +
            p.name.toUpperCase() + '</strong><span class="lsm-badge">' + p.dims + 'd</span></div>' +
            '<div style="font-size:11px;color:#94a3b8;margin-top:4px;">' + p.text_embed_id + '</div>' +
            '<div style="font-size:11px;color:#64748b;margin-top:2px;">' + p.notes + '</div>';
          btn.onclick = function () {
            selectedProfile = p.name;
            if (stEl) stEl.textContent = "Applying " + p.name + " profile…";
            apiJson(base + "/v1/setup/apply", {
              method: "POST",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({ profile: p.name, all_detected: false, install_service: false }),
            }).then(function () {
              if (stEl) stEl.textContent = "Profile updated to " + p.name + " ✓";
              refreshModalData();
            });
          };
          profEl.appendChild(btn);
        });
      }

      if (agEl && Array.isArray(ag.agents)) {
        agEl.innerHTML = "";
        ag.agents.forEach(function (a) {
          var card = document.createElement("div");
          card.className = "lsm-agent";
          var badgeCls = a.configured ? "ok" : (a.detected ? "det" : "");
          var badgeTxt = a.configured ? "Configured" : (a.detected ? "Detected" : "Not detected");
          card.innerHTML =
            '<div class="lsm-agent-row"><strong>' + a.name + '</strong><span class="lsm-badge ' + badgeCls + '">' + badgeTxt + '</span></div>' +
            '<div style="font-size:11px;color:#94a3b8;">' + a.method + ' · ' + (a.config_path || a.skills_dir || a.instructions_path || "CLI skill") + '</div>';
          var row = document.createElement("div");
          row.className = "lsm-agent-row";
          var actBtn = document.createElement("button");
          actBtn.type = "button";
          actBtn.className = "btn btn-sm " + (a.configured ? "" : "btn-accent");
          actBtn.textContent = a.configured ? "Uninstall" : "Install";
          actBtn.onclick = function () {
            actBtn.disabled = true;
            var ep = base + "/v1/agents/" + encodeURIComponent(a.id) + (a.configured ? "/uninstall" : "/install");
            apiJson(ep, { method: "POST" }).then(function (r) {
              if (stEl) stEl.textContent = (r && r.ok) ? ((a.configured ? "Removed " : "Configured ") + a.name + " ✓") : ("Error: " + (r && r.error));
              refreshModalData();
            });
          };
          var tstBtn = document.createElement("button");
          tstBtn.type = "button";
          tstBtn.className = "btn btn-sm";
          tstBtn.textContent = "Test";
          tstBtn.onclick = function () {
            apiJson(base + "/v1/agents/" + encodeURIComponent(a.id) + "/test", { method: "POST" }).then(function (r) {
              var rep = (r && r.report) || {};
              if (stEl) stEl.textContent = a.name + ": " + ((rep.details && rep.details.join(" · ")) || (r && r.ok ? "OK" : "Not configured"));
            });
          };
          row.appendChild(actBtn);
          row.appendChild(tstBtn);
          card.appendChild(row);
          agEl.appendChild(card);
        });
      }

      var applyAll = document.getElementById("lsmApplyDetected");
      if (applyAll) {
        applyAll.onclick = function () {
          applyAll.disabled = true;
          if (stEl) stEl.textContent = "Configuring all detected coding agents…";
          apiJson(base + "/v1/setup/apply", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ profile: selectedProfile, all_detected: true, install_service: false }),
          }).then(function (r) {
            applyAll.disabled = false;
            var rep = (r && r.report) || {};
            if (stEl) stEl.textContent = "Applied to " + ((rep.applied_clients && rep.applied_clients.length) || 0) + " detected agent(s) ✓";
            refreshModalData();
          });
        };
      }

      var testAll = document.getElementById("lsmTestAll");
      if (testAll) {
        testAll.onclick = function () {
          apiJson(base + "/v1/setup/test", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({}),
          }).then(function (r) {
            var list = (r && r.results) || [];
            if (stEl) stEl.textContent = "Verified " + list.length + " configured agent(s) (" + (r && r.ok ? "all ok" : "check details") + ")";
          });
        };
      }
    });
  }

  function openSetupModal() {
    var modal = renderModal();
    modal.classList.remove("hidden");
    refreshModalData();
  }

  H.openSetupModal = openSetupModal;

  window.addEventListener("DOMContentLoaded", function () {
    setTimeout(function () {
      var base = baseUrl();
      if (!base) return;
      // Inject unobtrusive Setup & Agents button beside Harness Grid if present
      var harnessGrid = document.getElementById("harnessGrid");
      if (harnessGrid && harnessGrid.parentNode && !document.getElementById("btnOpenSetupWizard")) {
        var btn = document.createElement("button");
        btn.id = "btnOpenSetupWizard";
        btn.type = "button";
        btn.className = "btn btn-sm btn-accent";
        btn.style.marginBottom = "8px";
        btn.textContent = "Setup Wizard & 22 Agent Integrations";
        btn.onclick = openSetupModal;
        harnessGrid.parentNode.insertBefore(btn, harnessGrid);
      }

      try {
        if (localStorage.getItem(DISMISS_KEY) === "1") return;
      } catch (_) {}

      apiJson(base + "/v1/setup/status").then(function (st) {
        if (st && st.first_run) {
          openSetupModal();
        }
      });
    }, 800);
  });
})();
