/* Shared Local Model Detection, API Fingerprinting, Selection & Live Testing helpers. */
(function () {
  "use strict";
  var H = (window.__lociraHud = window.__lociraHud || {});
  var FG = H.FG || (window.FG = window.FG || {});
  var $ = H.$ || function (id) { return document.getElementById(id); };
  var state = H.state || (H.state = {});

  state.detectedEndpoints = state.detectedEndpoints || [];
  state.detectedAt = state.detectedAt || 0;
  state.discoverPromise = null;
  var listeners = {};

  function resolveBase() {
    if (state.data && state.data.baseUrl) return state.data.baseUrl;
    if (FG.api && FG.api.resolveBase) return FG.api.resolveBase() || "";
    return (window.location && /^https?:/.test(window.location.origin)) ? window.location.origin : "";
  }

  function notifyListeners() {
    var eps = state.detectedEndpoints || [];
    Object.keys(listeners).forEach(function (k) {
      var fn = listeners[k];
      if (typeof fn === "function") {
        try { fn(eps); } catch (_) {}
      }
    });
    try {
      window.dispatchEvent(new CustomEvent("locira:models-detected", { detail: { endpoints: eps } }));
    } catch (_) {}
  }

  function onUpdate(key, fn) {
    if (typeof key === "function") {
      listeners["anon_" + Math.random().toString(36).slice(2)] = key;
      return;
    }
    if (key && typeof fn === "function") {
      listeners[String(key)] = fn;
    }
  }

  function formatApiLabel(ep) {
    if (!ep) return "";
    var kind = ep.server_kind || "openai_compatible";
    var api = ep.api_type || "";
    if (!api || api === kind) return kind;
    return kind + " · " + api;
  }

  function formatServerOption(ep) {
    if (!ep) return "";
    var count = Array.isArray(ep.models) ? ep.models.length : 0;
    var suffix = count === 1 ? "1 model" : (count + " models");
    if (ep.error && String(ep.error).indexOf("Authentication required") !== -1) {
      suffix = "auth required";
    }
    return (ep.label || ep.api_base || ep.origin || "Server") + " · " + (ep.api_type || ep.server_kind || "api") + " · " + suffix;
  }

  function filterModelsForRole(models, role) {
    var list = Array.isArray(models) ? models.slice() : [];
    var norm = list.map(function (m) {
      if (typeof m === "string") return { id: m, role: "chat" };
      return { id: m.id || "", role: m.role || "chat", owned_by: m.owned_by || null, size_bytes: m.size_bytes || null };
    }).filter(function (m) { return !!m.id; });
    var target = role || "chat";
    norm.sort(function (a, b) {
      var aMatch = a.role === target ? 0 : 1;
      var bMatch = b.role === target ? 0 : 1;
      if (aMatch !== bMatch) return aMatch - bMatch;
      return a.id.localeCompare(b.id);
    });
    return norm;
  }

  function formatTestResult(res) {
    if (!res) return { text: "Test failed (empty response).", tone: "err" };
    var tag = [res.server_kind || res.provider || "", res.api_type || ""].filter(Boolean).filter(function (v, i, arr) {
      return arr.indexOf(v) === i;
    }).join(" · ");
    var ms = res.latency_ms != null ? (" in " + Math.round(res.latency_ms) + "ms") : "";
    if (res.ok) {
      return {
        text: "Connected ✓ [" + (tag || "ok") + "] " + (res.model || "") + ms + (res.sample ? (": " + res.sample) : ""),
        tone: "ok",
      };
    }
    return {
      text: "Failed [" + (tag || "error") + "] " + (res.model || "") + ": " + (res.error || "unreachable"),
      tone: "err",
    };
  }

  function setStatusLine(el, text, tone) {
    if (!el) return;
    el.textContent = text || "";
    el.style.color = tone === "ok" ? "#4ade80" : (tone === "err" ? "#fb7185" : "#94a3b8");
  }

  function populateDetectedServerSelect(sel, endpoints, preferredBase) {
    if (!sel) return;
    var list = Array.isArray(endpoints) ? endpoints : [];
    var prev = preferredBase || sel.value || "";
    sel.innerHTML = "";
    if (!list.length) {
      var empty = document.createElement("option");
      empty.value = "";
      empty.textContent = state.detectedAt ? "No local model servers detected" : "Click ⚡ Detect Local to scan…";
      sel.appendChild(empty);
      return;
    }
    var placeholder = document.createElement("option");
    placeholder.value = "";
    placeholder.textContent = "Select detected server (" + list.length + ")…";
    sel.appendChild(placeholder);
    list.forEach(function (ep, idx) {
      var opt = document.createElement("option");
      opt.value = String(idx);
      opt.textContent = formatServerOption(ep);
      sel.appendChild(opt);
    });
    if (prev !== "") {
      var matchIdx = list.findIndex(function (ep) {
        return ep.api_base === prev || ep.origin === prev;
      });
      if (matchIdx >= 0) sel.value = String(matchIdx);
    }
  }

  function populateModelSelectForRole(sel, models, role, selectedId, placeholder) {
    if (!sel) return;
    var sorted = filterModelsForRole(models, role);
    if (role === "chat") {
      var chatOnly = sorted.filter(function (m) {
        return m.role === "chat" || (selectedId && m.id === selectedId);
      });
      if (chatOnly.length) sorted = chatOnly;
    }
    sel.innerHTML = "";
    var pOpt = document.createElement("option");
    pOpt.value = "";
    pOpt.textContent = sorted.length ? (placeholder || "Pick model…") : "No models loaded — detect or probe";
    sel.appendChild(pOpt);
    var hasSelected = false;
    var mixedRoles = sorted.some(function (m) { return m.role !== role; });
    sorted.forEach(function (m) {
      var opt = document.createElement("option");
      opt.value = m.id;
      opt.textContent = mixedRoles && m.role ? (m.id + " [" + m.role + "]") : m.id;
      sel.appendChild(opt);
      if (selectedId && m.id === selectedId) hasSelected = true;
    });
    if (hasSelected) sel.value = selectedId;
  }

  function updateApiBadge(badgeEl, ep) {
    if (!badgeEl) return;
    if (!ep) {
      badgeEl.classList.add("hidden");
      return;
    }
    badgeEl.classList.remove("hidden", "is-ok", "is-err");
    if (ep.ok) {
      badgeEl.classList.add("is-ok");
      badgeEl.textContent = formatApiLabel(ep);
    } else if (ep.error && String(ep.error).indexOf("Authentication required") !== -1) {
      badgeEl.classList.add("is-err");
      badgeEl.textContent = formatApiLabel(ep) + " · key required";
    } else {
      badgeEl.classList.add("is-err");
      badgeEl.textContent = ep.api_type && ep.api_type !== "unknown" ? formatApiLabel(ep) : "unreachable";
    }
  }

  function discover(base, extraEndpoints, force) {
    base = base || resolveBase();
    if (!base) {
      return Promise.resolve({ ok: false, endpoints: [], error: "Demo mode — live server required" });
    }
    if (state.discoverPromise && !force) return state.discoverPromise;
    var extras = Array.isArray(extraEndpoints) ? extraEndpoints.filter(Boolean) : [];
    state.discoverPromise = FG.api.discoverLocalModels(base, extras).then(function (res) {
      state.discoverPromise = null;
      if (res && Array.isArray(res.endpoints)) {
        state.detectedEndpoints = res.endpoints;
        state.detectedAt = Date.now();
        notifyListeners();
      }
      return res;
    }).catch(function (err) {
      state.discoverPromise = null;
      return { ok: false, endpoints: [], error: String(err) };
    });
    return state.discoverPromise;
  }

  function probe(base, endpoint, provider, apiKey) {
    base = base || resolveBase();
    if (!base) {
      return Promise.resolve({ ok: false, models: [], error: "Demo mode — live server required" });
    }
    var payload = { endpoint: String(endpoint || "").trim() };
    if (provider && provider !== "auto") payload.provider = provider;
    if (apiKey && String(apiKey).trim()) payload.api_key = String(apiKey).trim();
    return FG.api.probeModelEndpoint(base, payload);
  }

  function test(base, payload) {
    base = base || resolveBase();
    if (!base) {
      return Promise.resolve({ ok: false, error: "Demo mode — live server required" });
    }
    return FG.api.testModel(base, payload || {});
  }

  function upsertEndpoint(ep) {
    if (!ep || (!ep.api_base && !ep.origin)) return;
    var key = ep.origin || ep.api_base;
    var arr = (state.detectedEndpoints || []).slice();
    var idx = arr.findIndex(function (x) { return (x.origin || x.api_base) === key; });
    if (idx >= 0) arr[idx] = ep;
    else arr.unshift(ep);
    state.detectedEndpoints = arr;
    state.detectedAt = Date.now();
    notifyListeners();
  }

  function findEndpointByUrl(url) {
    var target = String(url || "").trim().replace(/\/+$/, "").toLowerCase();
    if (!target) return null;
    return (state.detectedEndpoints || []).find(function (ep) {
      var b = String(ep.api_base || "").trim().replace(/\/+$/, "").toLowerCase();
      var o = String(ep.origin || "").trim().replace(/\/+$/, "").toLowerCase();
      return (b && (b === target || target.indexOf(o) === 0)) || (o && o === target);
    }) || null;
  }

  function bindSleepPanelControls() {
    var btnDet = $("btnDetectSleepModels");
    var selSrv = $("sleepDetectedSelect");
    var badge = $("sleepApiTypeBadge");
    var btnProbe = $("btnFetchSleepModels");
    var selMod = $("sleepModelSelect");
    var inpMod = $("setSleepModel");
    var inpBase = $("setSleepApiBase");
    var selProv = $("setSleepProvider");
    if (!btnDet && !selSrv && !selMod) return;

    function refreshSleepDropdowns() {
      var curBase = inpBase ? inpBase.value.trim() : "";
      populateDetectedServerSelect(selSrv, state.detectedEndpoints, curBase);
      var matched = findEndpointByUrl(curBase);
      if (matched) {
        updateApiBadge(badge, matched);
        populateModelSelectForRole(selMod, matched.models, "chat", inpMod ? inpMod.value.trim() : "", "Pick model…");
      }
    }
    onUpdate("sleep", refreshSleepDropdowns);
    refreshSleepDropdowns();

    if (btnDet) {
      btnDet.onclick = function () {
        var base = resolveBase();
        if (!base) {
          if (H.setSleepModelStatus) H.setSleepModelStatus("Demo mode — start live server to detect models.", "err");
          return;
        }
        btnDet.disabled = true;
        var origLbl = btnDet.textContent;
        btnDet.textContent = "Scanning…";
        if (H.setSleepModelStatus) H.setSleepModelStatus("Scanning local model servers…", "info");
        var extras = inpBase && inpBase.value.trim() ? [inpBase.value.trim()] : [];
        discover(base, extras, true).then(function (res) {
          btnDet.disabled = false;
          btnDet.textContent = origLbl;
          var eps = (res && res.endpoints) || [];
          refreshSleepDropdowns();
          if (eps.length) {
            var summary = eps.map(function (e) { return e.server_kind + " (" + (e.models ? e.models.length : 0) + ")"; }).join(", ");
            if (H.setSleepModelStatus) H.setSleepModelStatus("Found " + eps.length + " local server(s): " + summary, "ok");
          } else {
            if (H.setSleepModelStatus) H.setSleepModelStatus("No local model servers found on default ports.", "info");
          }
        });
      };
    }

    if (selSrv) {
      selSrv.onchange = function () {
        var idx = parseInt(selSrv.value, 10);
        var ep = isFinite(idx) ? state.detectedEndpoints[idx] : null;
        if (!ep) return;
        updateApiBadge(badge, ep);
        var nextProv = ep.sleep_provider || "openai_compatible";
        if (selProv) {
          if (Array.from(selProv.options).some(function (o) { return o.value === nextProv; })) {
            selProv.value = nextProv;
          } else {
            selProv.value = "openai_compatible";
          }
          if (H.updateSleepProviderVisibility) H.updateSleepProviderVisibility(selProv.value);
        }
        if (inpBase) inpBase.value = ep.api_base || ep.origin || "";
        var chatModels = filterModelsForRole(ep.models, "chat");
        if (H.setSleepDatalist) H.setSleepDatalist(chatModels.map(function (m) { return m.id; }));
        populateModelSelectForRole(selMod, ep.models, "chat", inpMod ? inpMod.value.trim() : "", "Pick model…");
        if (chatModels.length && inpMod) {
          inpMod.value = chatModels[0].id;
          if (selMod) selMod.value = chatModels[0].id;
        }
        if (H.patchStore) {
          H.patchStore({
            "sleep.provider": selProv ? selProv.value : nextProv,
            "sleep.api_base": inpBase ? inpBase.value.trim() : "",
            "sleep.model": inpMod ? inpMod.value.trim() : "",
          });
        }
        if (H.setSleepModelStatus) {
          H.setSleepModelStatus(
            "Selected " + ep.label + " [" + ep.api_type + "] · " + chatModels.length + " model(s). Click Test LLM to verify.",
            ep.ok ? "ok" : "info"
          );
        }
      };
    }

    if (selMod) {
      selMod.onchange = function () {
        var val = selMod.value;
        if (!val || !inpMod) return;
        inpMod.value = val;
        if (H.patchStore) H.patchStore({ "sleep.model": val });
      };
    }

    if (btnProbe && !btnProbe.dataset.probeBound) {
      btnProbe.dataset.probeBound = "1";
    }
  }

  function mountHarnessModelControls() {
    var host = $("attModelTools");
    var inpModel = $("setAttModel");
    if (!host || !inpModel) return;
    if (host.dataset.mounted === "1") {
      var existSel = $("attDetectedModelSelect");
      if (existSel) {
        var items = [];
        (state.detectedEndpoints || []).forEach(function (ep) {
          filterModelsForRole(ep.models, "chat").forEach(function (m) {
            items.push({ id: m.id, role: m.role, label: m.id + " (" + ep.server_kind + ")" });
          });
        });
        existSel.innerHTML = "";
        var pOpt = document.createElement("option");
        pOpt.value = "";
        pOpt.textContent = items.length ? "Pick detected model…" : "Click ⚡ Detect Local";
        existSel.appendChild(pOpt);
        items.forEach(function (it) {
          var o = document.createElement("option");
          o.value = it.id;
          o.textContent = it.label;
          existSel.appendChild(o);
        });
      }
      return;
    }
    host.dataset.mounted = "1";
    host.innerHTML = "";

    var bar = document.createElement("div");
    bar.className = "model-probe-bar";
    var btnDet = document.createElement("button");
    btnDet.type = "button";
    btnDet.className = "btn btn-sm";
    btnDet.textContent = "⚡ Detect Local";
    var selMod = document.createElement("select");
    selMod.id = "attDetectedModelSelect";
    var btnTest = document.createElement("button");
    btnTest.type = "button";
    btnTest.className = "btn btn-sm";
    btnTest.textContent = "Test Model";
    bar.appendChild(btnDet);
    bar.appendChild(selMod);
    bar.appendChild(btnTest);

    var stLine = document.createElement("div");
    stLine.id = "attModelTestStatus";
    stLine.className = "model-status-line";

    host.appendChild(bar);
    host.appendChild(stLine);

    function rebuildOptions() {
      var prev = inpModel.value.trim();
      selMod.innerHTML = "";
      var eps = state.detectedEndpoints || [];
      var entries = [];
      eps.forEach(function (ep) {
        var filtered = filterModelsForRole(ep.models, "chat");
        var chatOnly = filtered.filter(function (m) {
          return m.role === "chat" || (prev && m.id === prev);
        });
        var useList = chatOnly.length ? chatOnly : filtered;
        var hostTag = ep.label || ep.server_kind || ep.origin || "local";
        useList.forEach(function (m) {
          entries.push({
            id: m.id,
            api_base: ep.api_base || ep.origin,
            provider: ep.sleep_provider,
            label: m.id + " · " + hostTag + " (" + ep.api_type + ")",
          });
        });
      });
      var pOpt = document.createElement("option");
      pOpt.value = "";
      pOpt.textContent = entries.length ? ("Pick detected model (" + entries.length + ")…") : (state.detectedAt ? "No local models found" : "Click ⚡ Detect Local");
      selMod.appendChild(pOpt);
      entries.forEach(function (en, idx) {
        var o = document.createElement("option");
        o.value = String(idx);
        o.textContent = en.label;
        o.dataset.modelId = en.id;
        o.dataset.apiBase = en.api_base || "";
        o.dataset.provider = en.provider || "auto";
        selMod.appendChild(o);
      });
      if (prev) {
        var match = entries.findIndex(function (e) { return e.id === prev; });
        if (match >= 0) selMod.value = String(match);
      }
    }
    onUpdate("harness", rebuildOptions);
    rebuildOptions();

    btnDet.onclick = function () {
      var base = resolveBase();
      if (!base) { setStatusLine(stLine, "Demo mode — live server required.", "err"); return; }
      btnDet.disabled = true;
      btnDet.textContent = "Scanning…";
      discover(base, [], true).then(function (res) {
        btnDet.disabled = false;
        btnDet.textContent = "⚡ Detect Local";
        rebuildOptions();
        var eps = (res && res.endpoints) || [];
        setStatusLine(stLine, eps.length ? ("Detected " + eps.length + " local server(s).") : "No local model servers detected.", eps.length ? "ok" : "info");
      });
    };

    selMod.onchange = function () {
      var opt = selMod.options[selMod.selectedIndex];
      if (!opt || !opt.dataset.modelId) return;
      inpModel.value = opt.dataset.modelId;
      selMod.dataset.selectedBase = opt.dataset.apiBase || "";
      selMod.dataset.selectedProvider = opt.dataset.provider || "auto";
      if (H.patchStore) H.patchStore({ "attention.executor_model": inpModel.value.trim() });
      setStatusLine(stLine, "Selected " + opt.dataset.modelId + " [" + (opt.dataset.provider || "auto") + "].", "ok");
    };

    btnTest.onclick = function () {
      var base = resolveBase();
      if (!base) { setStatusLine(stLine, "Demo mode — live server required.", "err"); return; }
      var modelVal = inpModel.value.trim();
      var chosenBase = selMod.dataset.selectedBase || "";
      var chosenProv = selMod.dataset.selectedProvider || "auto";
      if (!chosenBase) {
        var found = (state.detectedEndpoints || []).find(function (ep) {
          return (ep.models || []).some(function (m) { return m.id === modelVal; });
        });
        if (found) {
          chosenBase = found.api_base || found.origin;
          chosenProv = found.sleep_provider || "auto";
        }
      }
      btnTest.disabled = true;
      btnTest.textContent = "Testing…";
      setStatusLine(stLine, "Testing executor model override…", "info");
      test(base, {
        role: "chat",
        provider: chosenProv,
        api_base: chosenBase || ($("setSleepApiBase") ? $("setSleepApiBase").value.trim() : ""),
        model: modelVal,
      }).then(function (res) {
        btnTest.disabled = false;
        btnTest.textContent = "Test Model";
        var fmt = formatTestResult(res);
        setStatusLine(stLine, fmt.text, fmt.tone);
      });
    };
  }

  function mountInferenceModelControls() {
    var host = $("inferModelTools");
    var selProv = $("setInferProvider");
    var inpBase = $("setInferApiBase");
    var inpEmb = $("setInferEmbedModel");
    var inpRer = $("setInferRerankModel");
    if (!host || !selProv || !inpBase) return;
    if (host.dataset.mounted === "1") return;
    host.dataset.mounted = "1";
    host.innerHTML = "";

    var bar = document.createElement("div");
    bar.className = "model-probe-bar";
    var btnDet = document.createElement("button");
    btnDet.type = "button";
    btnDet.className = "btn btn-sm";
    btnDet.textContent = "⚡ Detect Local";
    var selSrv = document.createElement("select");
    selSrv.id = "inferDetectedSelect";
    var btnProbe = document.createElement("button");
    btnProbe.type = "button";
    btnProbe.className = "btn btn-sm";
    btnProbe.textContent = "Probe URL";
    var badge = document.createElement("span");
    badge.id = "inferApiTypeBadge";
    badge.className = "model-api-badge hidden";
    bar.appendChild(btnDet);
    bar.appendChild(selSrv);
    bar.appendChild(btnProbe);
    bar.appendChild(badge);

    var pickRow = document.createElement("div");
    pickRow.className = "model-probe-bar";
    var selEmb = document.createElement("select");
    selEmb.id = "inferEmbedModelSelect";
    selEmb.title = "Pick Embedding Model";
    var selRer = document.createElement("select");
    selRer.id = "inferRerankModelSelect";
    selRer.title = "Pick Reranker Model";
    pickRow.appendChild(selEmb);
    pickRow.appendChild(selRer);

    var testRow = document.createElement("div");
    testRow.className = "model-probe-bar";
    var btnTestEmb = document.createElement("button");
    btnTestEmb.type = "button";
    btnTestEmb.className = "btn btn-sm";
    btnTestEmb.textContent = "Test Embed";
    var btnTestRer = document.createElement("button");
    btnTestRer.type = "button";
    btnTestRer.className = "btn btn-sm";
    btnTestRer.textContent = "Test Rerank";
    testRow.appendChild(btnTestEmb);
    testRow.appendChild(btnTestRer);

    var stLine = document.createElement("div");
    stLine.id = "inferModelTestStatus";
    stLine.className = "model-status-line";

    host.appendChild(bar);
    host.appendChild(pickRow);
    host.appendChild(testRow);
    host.appendChild(stLine);

    function refreshInferDropdowns(forcedEp) {
      var curBase = inpBase.value.trim();
      populateDetectedServerSelect(selSrv, state.detectedEndpoints, curBase);
      var ep = forcedEp || findEndpointByUrl(curBase);
      if (ep) {
        updateApiBadge(badge, ep);
        populateModelSelectForRole(selEmb, ep.models, "embed", inpEmb ? inpEmb.value.trim() : "", "Embed model…");
        populateModelSelectForRole(selRer, ep.models, "rerank", inpRer ? inpRer.value.trim() : "", "Rerank model…");
      } else {
        populateModelSelectForRole(selEmb, [], "embed", "", "Embed model…");
        populateModelSelectForRole(selRer, [], "rerank", "", "Rerank model…");
      }
    }
    onUpdate("inference", function () { refreshInferDropdowns(); });
    refreshInferDropdowns();

    btnDet.onclick = function () {
      var base = resolveBase();
      if (!base) { setStatusLine(stLine, "Demo mode — live server required.", "err"); return; }
      btnDet.disabled = true;
      btnDet.textContent = "Scanning…";
      var extras = inpBase.value.trim() ? [inpBase.value.trim()] : [];
      discover(base, extras, true).then(function (res) {
        btnDet.disabled = false;
        btnDet.textContent = "⚡ Detect Local";
        refreshInferDropdowns();
        var eps = (res && res.endpoints) || [];
        setStatusLine(stLine, eps.length ? ("Found " + eps.length + " local server(s).") : "No local servers found on default ports.", eps.length ? "ok" : "info");
      });
    };

    selSrv.onchange = function () {
      var idx = parseInt(selSrv.value, 10);
      var ep = isFinite(idx) ? state.detectedEndpoints[idx] : null;
      if (!ep) return;
      var nextProv = ep.inference_provider || "openai_compatible";
      if (Array.from(selProv.options).some(function (o) { return o.value === nextProv; })) {
        selProv.value = nextProv;
      } else {
        selProv.value = "openai_compatible";
      }
      inpBase.value = ep.api_base || ep.origin || "";
      refreshInferDropdowns(ep);
      var embList = filterModelsForRole(ep.models, "embed");
      var rerList = filterModelsForRole(ep.models, "rerank");
      if (embList.length && embList[0].role === "embed" && inpEmb) {
        inpEmb.value = embList[0].id;
        selEmb.value = embList[0].id;
      }
      if (rerList.length && rerList[0].role === "rerank" && inpRer) {
        inpRer.value = rerList[0].id;
        selRer.value = rerList[0].id;
      }
      if (H.patchStore) {
        H.patchStore({
          "inference.provider": selProv.value,
          "inference.api_base": inpBase.value.trim(),
          "inference.embed_model": inpEmb ? inpEmb.value.trim() : "",
          "inference.rerank_model": inpRer ? inpRer.value.trim() : "",
        });
      }
      setStatusLine(stLine, "Selected " + ep.label + " [" + ep.api_type + "].", ep.ok ? "ok" : "info");
    };

    btnProbe.onclick = function () {
      var base = resolveBase();
      var url = inpBase.value.trim();
      if (!base || !url) { setStatusLine(stLine, "Enter an Inference API Base URL first.", "err"); return; }
      btnProbe.disabled = true;
      btnProbe.textContent = "Probing…";
      probe(base, url, selProv.value).then(function (ep) {
        btnProbe.disabled = false;
        btnProbe.textContent = "Probe URL";
        if (ep && ep.ok) {
          upsertEndpoint(ep);
          if (ep.inference_provider && Array.from(selProv.options).some(function (o) { return o.value === ep.inference_provider; })) {
            selProv.value = ep.inference_provider;
          }
          if (ep.api_base) inpBase.value = ep.api_base;
          refreshInferDropdowns(ep);
          setStatusLine(stLine, "Detected " + ep.label + " [" + ep.api_type + "] · " + (ep.models || []).length + " model(s).", "ok");
        } else {
          updateApiBadge(badge, ep);
          setStatusLine(stLine, "Probe failed: " + ((ep && ep.error) || "unreachable"), "err");
        }
      });
    };

    selEmb.onchange = function () {
      if (!selEmb.value || !inpEmb) return;
      inpEmb.value = selEmb.value;
      if (H.patchStore) H.patchStore({ "inference.embed_model": selEmb.value });
    };
    selRer.onchange = function () {
      if (!selRer.value || !inpRer) return;
      inpRer.value = selRer.value;
      if (H.patchStore) H.patchStore({ "inference.rerank_model": selRer.value });
    };

    btnTestEmb.onclick = function () {
      var base = resolveBase();
      if (!base) { setStatusLine(stLine, "Demo mode — live server required.", "err"); return; }
      btnTestEmb.disabled = true;
      btnTestEmb.textContent = "Testing…";
      setStatusLine(stLine, "Testing embedding model…", "info");
      test(base, {
        role: "embed",
        provider: selProv.value,
        api_base: inpBase.value.trim(),
        model: inpEmb ? inpEmb.value.trim() : "",
      }).then(function (res) {
        btnTestEmb.disabled = false;
        btnTestEmb.textContent = "Test Embed";
        var fmt = formatTestResult(res);
        setStatusLine(stLine, "Embed: " + fmt.text, fmt.tone);
      });
    };

    btnTestRer.onclick = function () {
      var base = resolveBase();
      if (!base) { setStatusLine(stLine, "Demo mode — live server required.", "err"); return; }
      btnTestRer.disabled = true;
      btnTestRer.textContent = "Testing…";
      setStatusLine(stLine, "Testing reranker model…", "info");
      test(base, {
        role: "rerank",
        provider: selProv.value,
        api_base: inpBase.value.trim(),
        model: inpRer ? inpRer.value.trim() : "",
      }).then(function (res) {
        btnTestRer.disabled = false;
        btnTestRer.textContent = "Test Rerank";
        var fmt = formatTestResult(res);
        setStatusLine(stLine, "Rerank: " + fmt.text, fmt.tone);
      });
    };
  }

  function mountTrainerModelControls(ctx) {
    if (!ctx) return;
    var base = ctx.base || resolveBase();
    var barSel = $("trDetectedSelect");
    var badge = $("trApiTypeBadge");
    var btnDet = $("btnTrDetectModels");
    var btnTest = $("btnTrTestModel");
    var stLine = $("trModelTestStatus");
    var btnQuickDet = $("btnTrQuickDetect");
    var btnQuickTest = $("btnTrQuickTest");
    var quickSummary = $("trActiveModelSummary");

    function refreshSummary() {
      var epUrl = ctx.getEndpoint ? ctx.getEndpoint() : "";
      var modId = ctx.getModel ? ctx.getModel() : "";
      if (quickSummary) {
        quickSummary.textContent = (modId || "(no model)") + " @ " + (epUrl || "(no endpoint)");
      }
      populateDetectedServerSelect(barSel, state.detectedEndpoints, epUrl);
      var matched = findEndpointByUrl(epUrl);
      if (matched) updateApiBadge(badge, matched);
    }
    onUpdate("trainer", refreshSummary);
    refreshSummary();

    function runDetect(triggerBtn) {
      if (!base) { setStatusLine(stLine, "Demo mode — live server required.", "err"); return; }
      if (triggerBtn) { triggerBtn.disabled = true; triggerBtn.textContent = "Scanning…"; }
      setStatusLine(stLine, "Scanning local model servers…", "info");
      var extras = ctx.getEndpoint && ctx.getEndpoint() ? [ctx.getEndpoint()] : [];
      discover(base, extras, true).then(function (res) {
        if (triggerBtn) { triggerBtn.disabled = false; triggerBtn.textContent = "⚡ Detect Local"; }
        refreshSummary();
        var eps = (res && res.endpoints) || [];
        if (eps.length) {
          setStatusLine(stLine, "Found " + eps.length + " local server(s). Pick one or click Test Model.", "ok");
          if (ctx.onStatus) ctx.onStatus("Detected " + eps.length + " local model server(s).");
        } else {
          setStatusLine(stLine, "No local servers found on default ports.", "info");
        }
      });
    }

    function runTest(triggerBtn) {
      if (!base) { setStatusLine(stLine, "Demo mode — live server required.", "err"); return; }
      var epUrl = ctx.getEndpoint ? ctx.getEndpoint() : "";
      var modId = ctx.getModel ? ctx.getModel() : "";
      if (triggerBtn) { triggerBtn.disabled = true; triggerBtn.textContent = "Testing…"; }
      setStatusLine(stLine, "Testing " + (modId || "model") + " @ " + epUrl + "…", "info");
      test(base, {
        role: "chat",
        provider: "auto",
        api_base: epUrl,
        model: modId,
      }).then(function (res) {
        if (triggerBtn) { triggerBtn.disabled = false; triggerBtn.textContent = "Test Model"; }
        var fmt = formatTestResult(res);
        setStatusLine(stLine, fmt.text, fmt.tone);
        if (ctx.onStatus) ctx.onStatus(fmt.text);
        if (res && res.api_type && badge) {
          updateApiBadge(badge, { ok: !!res.ok, server_kind: res.server_kind, api_type: res.api_type, error: res.error });
        }
      });
    }

    if (btnDet) btnDet.onclick = function () { runDetect(btnDet); };
    if (btnQuickDet) btnQuickDet.onclick = function () { runDetect(btnQuickDet); };
    if (btnTest) btnTest.onclick = function () { runTest(btnTest); };
    if (btnQuickTest) btnQuickTest.onclick = function () { runTest(btnQuickTest); };

    if (barSel) {
      barSel.onchange = function () {
        var idx = parseInt(barSel.value, 10);
        var ep = isFinite(idx) ? state.detectedEndpoints[idx] : null;
        if (!ep) return;
        updateApiBadge(badge, ep);
        var chatModels = filterModelsForRole(ep.models, "chat");
        var modelIds = chatModels.map(function (m) { return m.id; });
        if (ctx.applyServer) ctx.applyServer(ep.api_base || ep.origin, modelIds, ep);
        refreshSummary();
        setStatusLine(stLine, "Selected " + ep.label + " [" + ep.api_type + "] · " + modelIds.length + " model(s).", ep.ok ? "ok" : "info");
      };
    }

    if (!state.detectedAt && base) {
      discover(base, ctx.getEndpoint && ctx.getEndpoint() ? [ctx.getEndpoint()] : [], false);
    }

    return { refreshSummary: refreshSummary, updateBadge: function (ep) { updateApiBadge(badge, ep); }, setStatus: function (t, tone) { setStatusLine(stLine, t, tone); } };
  }

  H.modelPicker = {
    discover: discover,
    probe: probe,
    test: test,
    upsertEndpoint: upsertEndpoint,
    findEndpointByUrl: findEndpointByUrl,
    filterModelsForRole: filterModelsForRole,
    formatServerOption: formatServerOption,
    formatApiLabel: formatApiLabel,
    formatTestResult: formatTestResult,
    populateDetectedServerSelect: populateDetectedServerSelect,
    populateModelSelectForRole: populateModelSelectForRole,
    updateApiBadge: updateApiBadge,
    setStatusLine: setStatusLine,
    onUpdate: onUpdate,
    bindSleepPanelControls: bindSleepPanelControls,
    mountHarnessModelControls: mountHarnessModelControls,
    mountInferenceModelControls: mountInferenceModelControls,
    mountTrainerModelControls: mountTrainerModelControls,
  };
})();
