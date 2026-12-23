/* Locira Brain Trainer — Frontend Controller (Standalone :8795 + Embedded /trainer/) */
(function () {
  const $ = (id) => document.getElementById(id);
  const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;' }[c]));

  // Automatically route API requests through Locira proxy when mounted under /trainer/,
  // or directly to /api when running standalone on :8795.
  const IS_MOUNTED = window.location.pathname.startsWith('/trainer');
  const API_BASE = IS_MOUNTED ? '/v1/trainer' : '/api';

  if (!IS_MOUNTED) {
    const back = $('backToLociraLink');
    if (back) back.href = 'http://127.0.0.1:8777/';
  }

  let selectedPreset = 'offline_mastery';
  let activeJobId = null;
  let sseSource = null;
  let discoveredServers = [];
  let lastPackRel = '';

  // ---------- Theme ----------
  const applyTheme = (t) => {
    document.documentElement.dataset.theme = t;
    localStorage.setItem('locira-trainer-theme', t);
    $('themeToggleIcon').textContent = t === 'dark' ? '☀' : '☾';
    $('themeToggleLabel').textContent = t === 'dark' ? 'Light' : 'Dark';
  };
  applyTheme(document.documentElement.dataset.theme || 'dark');
  $('themeToggleBtn').addEventListener('click', () => {
    applyTheme(document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark');
  });

  // ---------- Advanced Mode ----------
  const setAdvMode = (on) => {
    $('advSwitch').checked = on;
    $('advPanel').classList.toggle('hidden', !on);
    $('advStateText').textContent = on ? 'Power-user controls ON' : 'Simple 3-step UI';
    localStorage.setItem('locira-trainer-adv', on ? '1' : '0');
  };
  setAdvMode(localStorage.getItem('locira-trainer-adv') === '1');
  $('advSwitch').addEventListener('change', (e) => setAdvMode(e.target.checked));

  // ---------- Navigation ----------
  const VIEW_META = {
    train: ['Train a Brain', 'Teach your local LLM to actually learn knowledge — so it works 100% offline.'],
    library: ['Brains Library', 'All portable .ctxpack brains saved inside trainer/packs/.'],
    jobs: ['Runs & Logs', 'Inspect live training jobs, sandbox output, and audit summaries.'],
  };
  document.querySelectorAll('.nav-item[data-view]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const v = btn.dataset.view;
      document.querySelectorAll('.nav-item[data-view]').forEach((b) => b.classList.toggle('active', b === btn));
      document.querySelectorAll('.view').forEach((sec) => sec.classList.toggle('active', sec.id === 'view-' + v));
      $('viewTitle').textContent = VIEW_META[v][0];
      $('viewSub').textContent = VIEW_META[v][1];
      if (v === 'library') loadLibrary();
      if (v === 'jobs') loadJobs();
    });
  });

  // ---------- 3-Part Floating Tooltips ----------
  const tipEl = $('studioTip');
  let activeTip = null, tipTimer = null;
  const posTip = (target) => {
    const r = target.getBoundingClientRect();
    const tw = Math.min(310, window.innerWidth - 20);
    let left = r.left + r.width / 2 - tw / 2;
    left = Math.max(10, Math.min(left, window.innerWidth - tw - 10));
    tipEl.style.left = left + 'px';
    tipEl.style.top = '0px';
    const th = tipEl.offsetHeight || 80;
    const top = (r.top > th + 16) ? (r.top - th - 10) : (r.bottom + 10);
    tipEl.style.top = Math.max(8, top) + 'px';
  };
  const showTip = (target) => {
    const title = target.getAttribute('data-tip-title') || '';
    const what = target.getAttribute('data-tip-what') || '';
    const effect = target.getAttribute('data-tip-effect') || '';
    if (!what) return;
    tipEl.innerHTML =
      (title ? `<div class="tip-title">${esc(title)}</div>` : '') +
      `<div class="tip-what">${esc(what)}</div>` +
      (effect ? `<div class="tip-effect"><span class="tip-label">Effect:</span>${esc(effect)}</div>` : '');
    tipEl.setAttribute('aria-hidden', 'false');
    posTip(target);
    tipEl.classList.add('visible');
  };
  const hideTip = () => {
    clearTimeout(tipTimer);
    activeTip = null;
    tipEl.classList.remove('visible');
    tipEl.setAttribute('aria-hidden', 'true');
  };
  document.addEventListener('pointerover', (e) => {
    const t = e.target.closest('[data-tip-what]');
    if (!t) return hideTip();
    if (t === activeTip) return;
    activeTip = t;
    clearTimeout(tipTimer);
    tipTimer = setTimeout(() => { if (activeTip === t) showTip(t); }, 130);
  });
  document.addEventListener('pointerout', (e) => {
    if (!activeTip) return;
    const n = e.relatedTarget ? e.relatedTarget.closest('[data-tip-what]') : null;
    if (n !== activeTip) hideTip();
  });
  document.addEventListener('focusin', (e) => {
    const t = e.target.closest('[data-tip-what]');
    if (t) { activeTip = t; showTip(t); }
  });
  document.addEventListener('focusout', hideTip);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape') hideTip(); });
  window.addEventListener('scroll', hideTip, { passive: true });

  // ---------- Quick topic chips & Preset pills ----------
  document.querySelectorAll('.quick-chip').forEach((c) => {
    c.addEventListener('click', () => { $('topicInput').value = c.dataset.topic; });
  });
  const PRESET_DEFAULTS = {
    fast: { method: 'M9_scaled_error_driven_facts', target_memories: 40, max_search_queries: 4, max_pages_per_query: 2, enable_links: true, enable_sleep: false },
    offline_mastery: { method: 'M9_scaled_error_driven_facts', target_memories: 120, max_search_queries: 10, max_pages_per_query: 3, enable_links: true, enable_sleep: false },
    deep_research: { method: 'M7_curiosity_dream', target_memories: 180, max_search_queries: 14, max_pages_per_query: 3, enable_links: true, enable_sleep: true },
  };
  document.querySelectorAll('#presetSeg .seg-btn').forEach((b) => {
    b.addEventListener('click', () => {
      selectedPreset = b.dataset.preset;
      document.querySelectorAll('#presetSeg .seg-btn').forEach((x) => x.classList.toggle('active', x === b));
      const d = PRESET_DEFAULTS[selectedPreset];
      if (d) {
        $('methodSelect').value = d.method;
        $('targetMemInput').value = d.target_memories;
        $('maxQueriesInput').value = d.max_search_queries;
        $('maxPagesInput').value = d.max_pages_per_query;
        $('enableLinksSwitch').checked = d.enable_links;
        $('enableSleepSwitch').checked = d.enable_sleep;
      }
    });
  });

  // Drag-and-drop local text file into notesInput
  $('notesInput').addEventListener('dragover', (e) => { e.preventDefault(); });
  $('notesInput').addEventListener('drop', (e) => {
    e.preventDefault();
    const f = e.dataTransfer?.files?.[0];
    if (!f) return;
    const reader = new FileReader();
    reader.onload = () => { $('notesInput').value += ($('notesInput').value ? '\n\n' : '') + reader.result; };
    reader.readAsText(f);
  });

  // ---------- Status Discovery ----------
  async function refreshStatus() {
    try {
      const r = await fetch(`${API_BASE}/status`);
      const d = await r.json();
      if (d.online === false) {
        $('llmDot').className = 'chip-dot err';
        $('llmText').textContent = 'Trainer API offline';
        return;
      }
      discoveredServers = d.llm_servers || [];
      if (discoveredServers.length > 0) {
        const s0 = discoveredServers[0];
        $('llmDot').className = 'chip-dot ok';
        $('llmText').textContent = `LLM: ${s0.engine} (${s0.models.length})`;
        if (!$('llmUrlInput').value) $('llmUrlInput').value = s0.base_url;
        const sel = $('llmModelSelect');
        const prev = sel.value;
        sel.innerHTML = '';
        discoveredServers.forEach((srv) => {
          srv.models.forEach((m) => {
            const opt = document.createElement('option');
            opt.value = m;
            opt.textContent = m;
            opt.dataset.url = srv.base_url;
            sel.appendChild(opt);
          });
        });
        if (prev) sel.value = prev;
      } else {
        $('llmDot').className = 'chip-dot warn';
        $('llmText').textContent = 'LLM: none found';
        $('llmModelSelect').innerHTML = '<option value="local">local (custom)</option>';
      }

      if (d.locira && d.locira.online) {
        $('lociraDot').className = 'chip-dot ok';
        $('lociraText').textContent = `Locira: ${d.locira.brain_count} brains`;
        const back = $('backToLociraLink');
        if (back && !IS_MOUNTED) back.href = d.locira.url + '/';
      } else {
        $('lociraDot').className = 'chip-dot warn';
        $('lociraText').textContent = 'Locira: offline';
      }

      const sb = d.sandbox || {};
      if (sb.docker_running && sb.docker_image_ready) {
        $('sandboxDot').className = 'chip-dot ok';
        $('sandboxText').textContent = `Sandbox: Docker + Pi (${(sb.docker_image || '').split(':')[0]})`;
      } else if (sb.docker_running) {
        $('sandboxDot').className = 'chip-dot ok';
        $('sandboxText').textContent = 'Sandbox: Local (Docker avail)';
      } else {
        $('sandboxDot').className = 'chip-dot ok';
        $('sandboxText').textContent = 'Sandbox: Local Isolated';
      }
      if (d.docker_build && d.docker_build.status !== 'idle') {
        $('dockerBuildStatus').textContent = `Image build: ${d.docker_build.status}`;
      }
      const badge = $('navLibBadge');
      badge.textContent = d.library_count || 0;
      badge.classList.toggle('hidden', !d.library_count);
    } catch (e) {
      $('llmDot').className = 'chip-dot err';
      $('llmText').textContent = 'Trainer API offline';
    }
  }
  $('llmModelSelect').addEventListener('change', (e) => {
    const opt = e.target.selectedOptions[0];
    if (opt && opt.dataset.url) $('llmUrlInput').value = opt.dataset.url;
  });
  $('refreshBtn').addEventListener('click', refreshStatus);

  // ---------- Stage Stepper Helper ----------
  const STAGES = ['sandbox', 'research', 'distill', 'link_sleep', 'audit', 'export'];
  function updateStepper(curStage, pct, label) {
    $('progPct').textContent = `${pct}%`;
    $('progFill').style.width = `${pct}%`;
    $('progLabel').textContent = label || '';
    const idx = STAGES.indexOf(curStage);
    document.querySelectorAll('#stageStepper .step').forEach((el) => {
      const si = STAGES.indexOf(el.dataset.stage);
      el.classList.toggle('done', si < idx || pct >= 100);
      el.classList.toggle('active', si === idx && pct < 100);
    });
  }

  function appendMemCard(m) {
    const div = document.createElement('div');
    div.className = 'mem-item';
    div.dataset.tipTitle = m.title || 'Learned Memory';
    div.dataset.tipWhat = `Region: ${m.brain_region || 'neocortex'} — ${(m.content || '').slice(0, 220)}`;
    div.dataset.tipEffect = 'Distilled into this run’s standalone offline .ctxpack bundle.';
    div.innerHTML = `<div class="mem-item-head"><span class="mem-item-title">${esc(m.title)}</span><span class="mem-reg">${esc(m.brain_region)}</span></div><div class="mem-item-body">${esc(m.content)}</div>`;
    $('memStream').prepend(div);
  }

  function subscribeJob(jobId) {
    if (sseSource) sseSource.close();
    sseSource = new EventSource(`${API_BASE}/jobs/${encodeURIComponent(jobId)}/events`);
    sseSource.onmessage = (ev) => {
      let msg;
      try { msg = JSON.parse(ev.data); } catch { return; }
      const d = msg.data || {};
      if (msg.type === 'snapshot') {
        updateStepper(d.stage, d.pct, d.label);
        if (d.logs_tail) $('consoleBox').textContent = d.logs_tail.join('\n');
      } else if (msg.type === 'stage') {
        updateStepper(d.stage, d.pct, d.label);
      } else if (msg.type === 'log') {
        const box = $('consoleBox');
        box.textContent += (box.textContent ? '\n' : '') + d.msg;
        box.scrollTop = box.scrollHeight;
      } else if (msg.type === 'memory') {
        appendMemCard(d);
      } else if (msg.type === 'done') {
        $('stopBtn').classList.add('hidden');
        $('trainBtn').disabled = false;
        $('progTitle').textContent = `Brain Ready: ${d.brain_id}.ctxpack`;
        $('resultBar').classList.remove('hidden');
        $('resultStats').textContent = `${d.items} memories · ${d.edges} links · avg ${d.avg_words} words · ${((d.pointer_rate || 0)*100).toFixed(1)}% pointers · ${d.elapsed_s}s`;
        const rel = d.rel_path || '';
        lastPackRel = rel;
        $('downloadPackBtn').href = `${API_BASE}/brains/download?path=${encodeURIComponent(rel)}`;
        refreshStatus();
        sseSource.close();
      } else if (msg.type === 'error' || msg.type === 'cancelled') {
        $('stopBtn').classList.add('hidden');
        $('trainBtn').disabled = false;
        $('progTitle').textContent = msg.type === 'error' ? `Failed: ${d.error}` : 'Cancelled';
        sseSource.close();
      }
    };
  }

  // ---------- Start / Stop ----------
  $('trainBtn').addEventListener('click', async () => {
    const topic = $('topicInput').value.trim();
    const llm_base_url = $('llmUrlInput').value.trim();
    const llm_model = $('llmModelSelect').value.trim();
    if (!topic) { alert('Please enter a topic for your brain to learn.'); return; }
    if (!llm_base_url || !llm_model) { alert('Please configure an LLM endpoint and model.'); return; }

    $('progressCard').classList.remove('hidden');
    $('resultBar').classList.add('hidden');
    $('memStream').innerHTML = '';
    $('consoleBox').textContent = '';
    $('progTitle').textContent = `Training: ${topic}`;
    $('trainBtn').disabled = true;
    $('stopBtn').classList.remove('hidden');

    const payload = {
      topic,
      brain_id: $('brainIdInput').value.trim(),
      preset: selectedPreset,
      llm_base_url,
      llm_model,
      notes_text: $('notesInput').value,
      sandbox_engine: $('sandboxEngineSelect').value,
      docker_memory: $('dockerMemInput').value.trim() || '2g',
      docker_cpus: $('dockerCpuInput').value.trim() || '2',
      enable_websearch: $('enableWebSwitch').checked,
      websearch_provider: $('wsProviderSelect').value,
      websearch_api_key: $('wsKeyInput').value.trim(),
      searxng_url: $('wsProviderSelect').value === 'searxng' ? $('wsKeyInput').value.trim() : '',
      max_search_queries: parseInt($('maxQueriesInput').value, 10) || 10,
      max_pages_per_query: parseInt($('maxPagesInput').value, 10) || 3,
      method: $('methodSelect').value,
      target_memories: parseInt($('targetMemInput').value, 10) || 120,
      temperature: parseFloat($('tempInput').value) || 0.2,
      anti_pointer_strict: $('strictPtrSwitch').checked,
      enable_links: $('enableLinksSwitch').checked,
      enable_sleep: $('enableSleepSwitch').checked,
    };

    const r = await fetch(`${API_BASE}/jobs/start`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(payload) });
    const d = await r.json();
    if (!d.ok) {
      $('trainBtn').disabled = false;
      $('stopBtn').classList.add('hidden');
      alert(d.error || 'Failed to start job');
      return;
    }
    activeJobId = d.job.id;
    subscribeJob(activeJobId);
  });

  $('stopBtn').addEventListener('click', async () => {
    if (activeJobId) {
      await fetch(`${API_BASE}/jobs/stop`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ job_id: activeJobId }) });
    }
  });

  $('installPackBtn').addEventListener('click', async () => {
    if (!lastPackRel) return;
    const mode = $('installModeSelect') ? $('installModeSelect').value : 'sub-brain';
    const r = await fetch(`${API_BASE}/brains/install`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ path: lastPackRel, mode }) });
    const d = await r.json();
    alert(d.ok ? `Installed into Locira (${mode})!` : `Install note: ${d.stderr || d.error || d.stdout}`);
  });

  $('buildDockerBtn').addEventListener('click', async () => {
    const r = await fetch(`${API_BASE}/sandbox/build-image`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}' });
    const d = await r.json();
    $('dockerBuildStatus').textContent = d.ok ? 'Building… check status soon.' : `Error: ${d.error}`;
  });

  // ---------- Library ----------
  async function loadLibrary() {
    const r = await fetch(`${API_BASE}/brains`);
    const d = await r.json();
    const box = $('libraryContainer');
    const list = d.brains || [];
    if (!list.length) {
      box.innerHTML = '<div class="hint-sm">No .ctxpack brains yet. Train one to get started!</div>';
      return;
    }
    box.innerHTML = list.map((b) => `
      <div class="lib-card" data-tip-title="${esc(b.name || b.brain_id)}" data-tip-what="Method: ${esc(b.method)} | Model: ${esc(b.model || '—')} | Size: ${b.size_kb} KB" data-tip-effect="Install directly into Locira or download the portable .ctxpack.">
        <div class="lib-card-head">
          <span class="lib-title">${esc(b.name || b.brain_id)}</span>
          <span class="mem-reg">${esc(b.method === 'legacy-pack' ? 'archive' : b.group)}</span>
        </div>
        <div class="lib-meta">${b.items} memories &middot; ${b.edges} links${b.avg_words ? ` &middot; ${b.avg_words} avg w` : ''}${b.pointer_rate ? ` &middot; ${(b.pointer_rate*100).toFixed(1)}% ptr` : ''} &middot; ${b.size_kb} KB</div>
        <div class="lib-actions">
          <a class="btn btn-sm" href="${API_BASE}/brains/download?path=${encodeURIComponent(b.rel_path)}">↓ .ctxpack</a>
          <button type="button" class="btn btn-accent btn-sm install-btn" data-path="${esc(b.rel_path)}">Install</button>
        </div>
      </div>
    `).join('');
    box.querySelectorAll('.install-btn').forEach((btn) => {
      btn.addEventListener('click', async () => {
        const mode = $('libInstallMode') ? $('libInstallMode').value : 'sub-brain';
        btn.disabled = true;
        try {
          const res = await fetch(`${API_BASE}/brains/install`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ path: btn.dataset.path, mode }) });
          const jd = await res.json();
          alert(jd.ok ? `Installed into Locira (${mode})!` : `Install error: ${jd.stderr || jd.error}`);
        } finally {
          btn.disabled = false;
        }
      });
    });
  }
  $('refreshLibBtn').addEventListener('click', loadLibrary);

  async function loadJobs() {
    const r = await fetch(`${API_BASE}/jobs`);
    const d = await r.json();
    const list = d.jobs || [];
    $('jobsList').innerHTML = list.length ? list.map((j) =>
      `<div style="padding:8px 0; border-bottom:1px solid var(--border-subtle); display:flex; justify-content:space-between;"><span><strong>${esc(j.topic)}</strong> (${esc(j.engine)} · ${esc(j.method)})</span><span>${esc(j.status)} · ${j.pct}%</span></div>`
    ).join('') : '<div class="hint-sm" style="margin-bottom:10px;">No jobs run in this session yet.</div>';
  }

  refreshStatus();
})();
