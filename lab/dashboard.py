#!/usr/bin/env python3
"""Live 5-tab Widescreen Leaderboard, Control Center, Per-Task Cost, Cross-Run Progression, and H2H Statistics UI."""
from __future__ import annotations

import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Any, Callable

_HTML_TEMPLATE = r"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>Locira vs Hermes Stock Brain — Self-Improvement Arena</title>
<style>
  :root {
    --bg: #070b13; --panel: #0f1624; --panel2: #0b111c; --panel3: #151f32;
    --border: #1e2c44; --border-hi: #2d4266;
    --text: #e2e8f0; --muted: #94a3b8; --dim: #64748b;
    --locira: #10b981; --control: #f59e0b; --fail: #ef4444;
    --comp: #38bdf8; --accent: #6366f1; --violet: #8b5cf6;
  }
  * { box-sizing: border-box; }
  body {
    margin: 0; padding: 20px 24px 36px;
    background: var(--bg); color: var(--text);
    font-family: system-ui, -apple-system, Segoe UI, Roboto, sans-serif;
    line-height: 1.45;
  }
  .wrap { max-width: 1680px; margin: 0 auto; display: grid; gap: 18px; }
  .topbar { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 14px; }
  h1 { margin: 0; font-size: 23px; font-weight: 750; letter-spacing: -0.015em; color: #f8fafc; }
  h2 { margin: 0 0 10px; font-size: 13.5px; font-weight: 700; color: #f8fafc; text-transform: uppercase; letter-spacing: .045em; display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .sub { color: var(--muted); font-size: 13px; margin-top: 4px; }
  .mono { font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; }
  .row { display: flex; flex-wrap: wrap; gap: 10px; align-items: center; }

  /* Primary Top Tabs */
  .tabs {
    display: flex; flex-wrap: wrap; gap: 8px;
    border-bottom: 1px solid var(--border);
    padding-bottom: 10px;
  }
  .tab-btn {
    background: var(--panel2); color: var(--muted);
    border: 1px solid var(--border); border-bottom: 2px solid transparent;
    padding: 10px 18px; border-radius: 10px;
    cursor: pointer; font-size: 13.5px; font-weight: 650;
    transition: all .15s ease;
    display: inline-flex; align-items: center; gap: 8px;
  }
  .tab-btn:hover { color: #fff; border-color: var(--border-hi); background: var(--panel); }
  .tab-btn.active {
    background: var(--panel3); color: #fff;
    border-color: var(--border-hi);
    border-bottom-color: var(--locira);
    box-shadow: 0 4px 16px rgba(16, 185, 129, 0.12);
  }
  .tab-panel { display: none; gap: 18px; }
  .tab-panel.active { display: grid; }

  /* Inner Chart Sub-Tabs */
  .subtabs {
    display: flex; flex-wrap: wrap; gap: 6px;
    background: var(--panel2); border: 1px solid var(--border);
    padding: 5px; border-radius: 10px;
  }
  .subtab-btn {
    background: transparent; color: var(--muted); border: 1px solid transparent;
    padding: 7px 14px; border-radius: 7px; cursor: pointer;
    font-size: 12.5px; font-weight: 600; transition: all .12s ease;
  }
  .subtab-btn:hover { color: #f8fafc; background: rgba(255,255,255,0.04); }
  .subtab-btn.active {
    background: #1a273d; color: #fff; border-color: #2f4569;
    box-shadow: 0 2px 8px rgba(0,0,0,0.28);
  }

  .card {
    background: var(--panel); border: 1px solid var(--border);
    border-radius: 14px; padding: 18px 20px;
  }
  .chart-stage-header {
    display: flex; flex-wrap: wrap; justify-content: space-between;
    align-items: center; gap: 12px; margin-bottom: 10px;
  }
  .grid-kpi { display: grid; grid-template-columns: repeat(auto-fit, minmax(235px, 1fr)); gap: 14px; }
  .grid-4 { display: grid; grid-template-columns: repeat(auto-fit, minmax(250px, 1fr)); gap: 14px; }
  .grid-2 { display: grid; grid-template-columns: repeat(auto-fit, minmax(520px, 1fr)); gap: 16px; }

  .btn {
    background: #1b263b; color: #e2e8f0; border: 1px solid #324461;
    padding: 8px 14px; border-radius: 8px; text-decoration: none;
    font-size: 13px; font-weight: 600; cursor: pointer;
    display: inline-flex; align-items: center; gap: 6px;
    transition: border-color .12s, background .12s;
  }
  .btn:hover { border-color: var(--locira); color: #fff; background: #22304a; }
  .btn-sm { padding: 5px 10px; font-size: 12px; border-radius: 7px; }
  .btn-start { background: #065f46; border-color: #10b981; color: #ecfdf5; }
  .btn-start:hover { background: #047857; }
  .btn-stop { background: #7f1d1d; border-color: #ef4444; color: #fef2f2; }
  .btn-stop:hover { background: #991b1b; }
  .btn-sleep { background: #312e81; border-color: #6366f1; color: #eef2ff; }
  .btn-sleep:hover { background: #3730a3; }
  .btn:disabled { opacity: 0.45; cursor: not-allowed; }

  .ctrl-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(160px, 1fr)); gap: 10px; align-items: end; }
  label { display: grid; gap: 5px; font-size: 11px; color: var(--muted); text-transform: uppercase; letter-spacing: .04em; cursor: help; }
  input, select {
    background: var(--panel2); color: var(--text); border: 1px solid var(--border);
    border-radius: 7px; padding: 7px 10px; font-size: 13px; width: 100%;
  }
  select.inline-select { width: auto; padding: 6px 10px; font-size: 12.5px; font-weight: 600; }
  input[type="checkbox"] { width: auto; padding: 0; margin: 0; accent-color: var(--locira); cursor: pointer; }

  .graph-chip {
    display: inline-flex; align-items: center; gap: 6px; padding: 5px 10px;
    border-radius: 8px; background: var(--panel2); border: 1px solid var(--border);
    font-size: 12px; color: var(--text); cursor: pointer; text-transform: none; letter-spacing: 0; user-select: none;
  }
  .graph-chip.unchecked { opacity: 0.5; }
  .launcher-summary {
    display: inline-flex; flex-wrap: wrap; gap: 8px; align-items: center;
    font-size: 12px; color: var(--muted); background: var(--panel2);
    border: 1px solid var(--border); padding: 4px 10px; border-radius: 8px;
  }

  .winner-banner {
    border-radius: 14px; padding: 16px 20px;
    display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 16px;
    border: 1px solid var(--border);
    background: linear-gradient(95deg, rgba(16,185,129,0.13), rgba(15,22,36,0.96));
  }
  .winner-banner.control-win { background: linear-gradient(95deg, rgba(245,158,11,0.14), rgba(15,22,36,0.96)); }
  .winner-banner.tie-win { background: linear-gradient(95deg, rgba(99,102,241,0.14), rgba(15,22,36,0.96)); }

  .kpi-card { cursor: help; transition: border-color .14s ease; }
  .kpi-card:hover { border-color: var(--border-hi); }
  .kpi-title { color: var(--muted); font-size: 11px; font-weight: 650; text-transform: uppercase; letter-spacing: .05em; display: flex; align-items: center; gap: 4px; }
  .kpi-val { font-size: 30px; font-weight: 750; margin: 5px 0 4px; font-variant-numeric: tabular-nums; color: #f8fafc; }
  .kpi-sub { color: var(--muted); font-size: 12.5px; line-height: 1.4; }
  .kpi-delta { font-size: 12px; font-weight: 650; margin-top: 4px; }

  .locira { color: var(--locira); }
  .control { color: var(--control); }
  .comp { color: var(--comp); }
  .violet { color: var(--violet); }
  .fail-txt { color: #f87171; }
  .locira-bg { background: var(--locira); }
  .control-bg { background: var(--control); }
  .comp-bg { background: var(--comp); }
  .violet-bg { background: var(--violet); }

  table { width: 100%; border-collapse: collapse; font-size: 13px; font-variant-numeric: tabular-nums; }
  th, td { text-align: left; padding: 10px 10px; border-bottom: 1px solid #192438; vertical-align: middle; }
  th { color: var(--muted); font-weight: 650; font-size: 11.5px; text-transform: uppercase; letter-spacing: .035em; white-space: nowrap; }
  th[data-tip] { cursor: help; }
  tr.clickable { cursor: pointer; }
  tr.clickable:hover { background: rgba(255,255,255,0.035); }
  tr.selected-row { background: rgba(16,185,129,0.09); }

  .pill { display: inline-block; padding: 2px 8px; border-radius: 6px; font-size: 11px; font-weight: 700; letter-spacing: .02em; }
  .pass { background: rgba(16,185,129,.18); color: #34d399; }
  .comp-pill { background: rgba(56,189,248,.16); color: #7dd3fc; }
  .fail { background: rgba(239,68,68,.16); color: #fca5a5; }
  .tie { background: rgba(148,163,184,.18); color: #cbd5e1; }
  .ctlpill { background: rgba(245,158,11,.18); color: #fbbf24; }
  .badge { background: #1e293b; color: #7dd3fc; padding: 2px 8px; border-radius: 5px; font-size: 11px; font-weight: 600; }

  .legend { display: flex; flex-wrap: wrap; gap: 18px; font-size: 12.5px; color: var(--muted); margin-bottom: 8px; align-items: center; }
  .dot { display: inline-block; width: 10px; height: 10px; border-radius: 50%; margin-right: 6px; }
  .swatch-sq { display: inline-block; width: 11px; height: 11px; border-radius: 3px; margin-right: 6px; vertical-align: middle; }

  .logbox {
    background: #05080f; border: 1px solid var(--border); border-radius: 10px;
    padding: 14px; font-size: 12.5px; line-height: 1.5;
    max-height: 560px; overflow-y: auto; white-space: pre-wrap; color: #cbd5e1;
  }
  .muted { color: var(--muted); }
  .tier-row { display: grid; grid-template-columns: 145px 1fr; align-items: center; gap: 12px; margin-bottom: 12px; }
  .cmp-bar-row { display: grid; grid-template-columns: 195px 1fr; align-items: center; gap: 12px; margin-bottom: 11px; }
  .bar-wrap {
    position: relative; background: #0b111d; border: 1px solid #1e2b42; border-radius: 7px;
    height: 24px; overflow: hidden; display: flex; align-items: center; justify-content: space-between;
    padding: 0 10px; margin-bottom: 4px;
  }
  .bar { position: absolute; left: 0; top: 0; bottom: 0; opacity: 0.28; transition: width .2s ease; }
  .bar-wrap span { position: relative; z-index: 1; font-size: 12px; font-variant-numeric: tabular-nums; }

  .info-dot {
    display: inline-flex; align-items: center; justify-content: center;
    width: 15px; height: 15px; border-radius: 50%;
    background: #1c283d; border: 1px solid #35496b; color: #94a3b8;
    font-size: 10px; font-weight: 700; cursor: help;
    margin-left: 4px; vertical-align: middle; text-transform: none; letter-spacing: 0; user-select: none;
    flex-shrink: 0;
  }
  [data-tip] .info-dot { pointer-events: none; }
  .info-dot:hover { border-color: var(--comp); color: #fff; background: #263856; }

  .chart-sub { color: var(--muted); font-size: 12.5px; margin: 0 0 10px; line-height: 1.45; }
  .chart-svg { background: var(--panel2); border: 1px solid #182338; border-radius: 12px; display: block; width: 100%; height: auto; }
  .hover-guide { opacity: 0; transition: opacity .1s; pointer-events: none; }
  .hover-col:hover .hover-guide { opacity: 1; }
  .hover-col:hover .hover-bg { fill: rgba(148,163,184,0.06); }
  .scatter-pt { cursor: pointer; transition: transform .1s ease; }

  #uiTooltip {
    position: fixed; z-index: 9999; pointer-events: none; display: none;
    max-width: 390px; background: rgba(8, 13, 24, 0.98);
    border: 1px solid #364b70; border-radius: 11px; padding: 11px 13px;
    box-shadow: 0 14px 36px rgba(0,0,0,0.65);
    font-size: 12.5px; line-height: 1.5; color: #e2e8f0;
  }
  .tt-title { font-weight: 700; color: #f8fafc; margin-bottom: 6px; font-size: 13px; }
  .tt-row { display: flex; justify-content: space-between; gap: 16px; margin: 3px 0; font-variant-numeric: tabular-nums; }
  .tt-cmp { margin-top: 7px; padding-top: 7px; border-top: 1px solid #1e293b; font-weight: 650; color: #e2e8f0; }
  .tt-note { margin-top: 6px; color: #94a3b8; font-size: 12px; }
</style>
</head>
<body>
<div class="wrap">
  <div class="topbar">
    <div>
      <h1>Locira vs. Hermes Stock Brain — Self-Improvement Arena</h1>
      <div class="sub" id="subHeader">Loading...</div>
    </div>
    <div class="row">
      <button class="btn" id="btnJumpLive" style="display:none;border-color:var(--locira);color:var(--locira);" onclick="jumpToLiveRun()" data-tip-title="Jump to Live Run" data-tip="Switches away from historical inspection back to the currently running benchmark test.">▶ Jump to Live Run</button>
      <button class="btn btn-stop" id="btnQuickStop" onclick="stopRun()" data-tip-title="Stop Active Test" data-tip="Gracefully stops the active benchmark orchestrator and cleans up running Docker lab containers.">■ Stop Test</button>
      <a class="btn" id="brainLink" href="http://127.0.0.1:8791/" target="_blank" rel="noopener" onclick="return openBrainViewer(event)" data-tip-title="Open 3D Memory Brain" data-tip="Opens the interactive 3D graph of Locira's stored memories, lessons, links, and discoveries on port 8791.">Open 3D Brain (:8791)</a>
    </div>
  </div>

  <div class="tabs">
    <button class="tab-btn active" data-tab="overview" onclick="switchTab('overview')" data-tip-title="Overview & Control" data-tip="Launch tests, view headline win/loss & real-world cost KPIs, inspect full-width cycle charts, and compare arm standings.">Overview &amp; Control</button>
    <button class="tab-btn" data-tab="tasks" onclick="switchTab('tasks')" data-tip-title="Per-Task Analysis" data-tip="Inspect tokens, solve time, reasoning share, turns, and speed for every individual exam task side by side.">Per-Task Analysis</button>
    <button class="tab-btn" data-tab="crossrun" onclick="switchTab('crossrun')" data-tip-title="Cross-Run Progress" data-tip="Track pass rate, total time, total tokens, tokens/solved, and the Accuracy-vs-Cost frontier across sequential runs.">Cross-Run Progress</button>
    <button class="tab-btn" data-tab="h2h" onclick="switchTab('h2h')" data-tip-title="Head-to-Head & Efficiency" data-tip="Full side-by-side scorecard with visual comparison bars, difficulty tiers, prompt cache efficiency, and reasoning overhead.">Head-to-Head &amp; Efficiency</button>
    <button class="tab-btn" data-tab="brain" onclick="switchTab('brain')" data-tip-title="Locira Brain & Logs" data-tip="Monitor Locira's memory graph growth, mastery gate promotions, curiosity discoveries, practice cycle costs, and live logs.">Locira Brain &amp; Logs</button>
  </div>

  <!-- TAB 1: OVERVIEW & CONTROL -->
  <div class="tab-panel active" id="tab-overview">
    <div class="card" id="controlCard">
      <div class="row" style="justify-content:space-between; margin-bottom:10px;">
        <div class="row" style="gap:10px;">
          <h2 style="margin:0;">Test Launcher &amp; Brain Persistence Controls <span class="info-dot" data-tip="Configure and launch side-by-side or Locira-only benchmark runs, or trigger manual Sleep & Dream consolidation.">?</span></h2>
          <span class="launcher-summary" id="launcherSummary"></span>
        </div>
        <button class="btn btn-sm" id="btnToggleLauncher" onclick="toggleLauncher()" data-tip-title="Collapse / Expand Launcher" data-tip="Folds away the test launcher form so KPIs and full-width graphs occupy more screen height.">▾ Collapse</button>
      </div>
      <div id="launcherBody">
        <div class="ctrl-grid">
          <label data-tip-title="Agent Harness" data-tip="Selects which coding agent executes tasks and memory hooks inside the sandboxed container (Hermes Agent or Pi Coding Agent).">Agent Harness<span class="info-dot">?</span><select id="inAgent"><option value="hermes">Hermes Agent (hermes)</option><option value="pi">Pi Coding Agent (pi)</option></select></label>
          <label data-tip-title="Benchmark Track" data-tip="Selects the domain & verified test suite (e.g. Lean 4 theorem proving, Modern Zig, or PCB SPICE simulation).">Track<span class="info-dot">?</span><select id="inTrack"></select></label>
          <label data-tip-title="Locira Brain Profile" data-tip="Persistent memory directory under lab/brains/. 'main' or named profiles keep learning across runs; 'fresh' starts empty.">Brain Profile<span class="info-dot">?</span><select id="inBrain"></select></label>
          <label data-tip-title="Opponent Memory Mode" data-tip="Who Locira competes against: Hermes Stock Brain (standard memory), None (stateless), or Skip (Locira solo at full GPU speed).">Opponent Memory<span class="info-dot">?</span><select id="inCtlMem"><option value="hermes-stock">Hermes Stock Brain</option><option value="none">None (Stateless)</option><option value="skip">Skip (Locira Only — Full GPU)</option></select></label>
          <label data-tip-title="LLM Model Name" data-tip="Model identifier sent to the OpenAI-compatible inference server for both agents.">Model<span class="info-dot">?</span><input id="inModel" value="Inkling-2-Mini-IQ4R" /></label>
          <label data-tip-title="Reasoning Effort" data-tip="Thinking/reasoning token budget requested from the model (none = no thinking, max = full chain-of-thought).">Reasoning<span class="info-dot">?</span><select id="inReasoning"><option value="none">none</option><option value="low">low</option><option value="medium">medium</option><option value="high">high</option><option value="xhigh">xhigh</option><option value="max" selected>max</option></select></label>
          <label data-tip-title="Control Endpoint" data-tip="OpenAI-compatible /v1 API URL used by the opponent container.">Control Endpoint<span class="info-dot">?</span><input id="inCtlEp" value="http://host.docker.internal:8000/v1" /></label>
          <label data-tip-title="Locira Endpoint" data-tip="OpenAI-compatible /v1 API URL used by the Locira agent container.">Locira Endpoint<span class="info-dot">?</span><input id="inLocEp" value="http://host.docker.internal:8000/v1" /></label>
          <label data-tip-title="Cycles per Run" data-tip="Number of practice-study cycles executed in a single run before finalizing (0 = baseline exam only).">Cycles / Run<span class="info-dot">?</span><input id="inMaxCycles" type="number" min="0" value="4" /></label>
          <label data-tip-title="Repeat Runs" data-tip="How many sequential runs to chain back-to-back on the same persistent brain (0 = loop continuously until stopped).">Repeat Runs (0=∞)<span class="info-dot">?</span><input id="inRepeatRuns" type="number" min="0" value="0" /></label>
          <label data-tip-title="Eval Frequency" data-tip="Run the held-out exam every N practice cycles (e.g. 2 runs exam at C0, C2, C4...).">Eval Every<span class="info-dot">?</span><input id="inEvalEvery" type="number" min="1" value="2" /></label>
          <label data-tip-title="Sleep Frequency" data-tip="Run Locira's Sleep & Dream memory consolidation every N practice cycles.">Sleep Every<span class="info-dot">?</span><input id="inSleepEvery" type="number" min="1" value="1" /></label>
          <label data-tip-title="Exam Web Access" data-tip="Whether web search is disabled during held-out exams (off = closed-book memory test, on = open-book).">Exam Web<span class="info-dot">?</span><select id="inExamWeb"><option value="off">off (closed-book)</option><option value="on">on</option></select></label>
          <label data-tip-title="Exam Task Timeout" data-tip="Maximum wall-clock seconds allowed per individual exam task before terminating and marking timeout.">Exam Time Limit (s)<span class="info-dot">?</span><input id="inExamTimeLimit" type="number" min="15" value="600" /></label>
          <label data-tip-title="Practice Task Timeout" data-tip="Maximum wall-clock seconds allowed per deliberate-practice study task.">Study Time Limit (s)<span class="info-dot">?</span><input id="inStudyTimeLimit" type="number" min="30" value="600" /></label>
          <label data-tip-title="Max Turns per Task" data-tip="Maximum Hermes tool-calling iterations allowed per study/exam task.">Max Turns<span class="info-dot">?</span><input id="inMaxTurns" type="number" min="5" value="60" /></label>
          <label data-tip-title="Exam Task Subset" data-tip="Limit exams to the first N tasks for quick smoke tests (0 = run the full exam suite).">Exam Subset (0=All)<span class="info-dot">?</span><input id="inExamSubset" type="number" min="0" value="0" /></label>
          <label data-tip-title="Web Search Min Gap" data-tip="Minimum cooldown seconds between web fetches during study/research to avoid rate limits.">Web Min Gap (s)<span class="info-dot">?</span><input id="inWebGap" type="number" min="0" value="25" /></label>
          <label data-tip-title="Web Max per Hour" data-tip="Hourly cap on external web queries per container.">Web Max/Hour<span class="info-dot">?</span><input id="inWebHour" type="number" min="1" value="24" /></label>
          <label data-tip-title="Web Max per Session" data-tip="Maximum web searches allowed within a single task session.">Web Max/Session<span class="info-dot">?</span><input id="inWebSess" type="number" min="1" value="3" /></label>
        </div>
        <div class="row" style="margin-top:12px; justify-content:space-between;">
          <div class="row">
            <label style="display:flex;align-items:center;gap:6px;text-transform:none;font-size:12.5px;color:var(--text);" data-tip-title="Serialize LLM Turns" data-tip="Runs Locira and Opponent sequentially instead of concurrently so both get full single-GPU bandwidth without KV-cache thrashing.">
              <input id="inSerialize" type="checkbox" checked style="width:auto" /> Serialize LLM turns (single GPU) <span class="info-dot">?</span>
            </label>
            <label style="display:flex;align-items:center;gap:6px;text-transform:none;font-size:12.5px;color:var(--text);" data-tip-title="Organic Curiosity Only" data-tip="Disables pre-written track seeds.json so Locira only researches gaps discovered organically from its own practice failures and sleep dreams (real-world mode).">
              <input id="inNoSeeds" type="checkbox" checked style="width:auto" /> Organic curiosity only (no pre-written seeds) <span class="info-dot">?</span>
            </label>
            <span class="muted" id="ctrlMsg" style="font-size:12.5px;"></span>
          </div>
          <div class="row">
            <button class="btn btn-sleep" id="btnSleep" onclick="sleepNow()" data-tip-title="Sleep & Dream Now" data-tip="Runs Locira's 4-pass offline Sleep, Dreaming, and Recursive Self-Improvement consolidation immediately on the selected brain.">Sleep &amp; Dream Now</button>
            <button class="btn btn-start" id="btnStart" onclick="startRun()" data-tip-title="Start Arena Test" data-tip="Launches a new benchmark run with the settings above and begins live monitoring.">▶ Start Test</button>
            <button class="btn btn-stop" id="btnStop" onclick="stopRun()" data-tip-title="Stop Active Test" data-tip="Stops the running benchmark orchestrator and tears down active worker containers.">■ Stop Test</button>
          </div>
        </div>
      </div>
    </div>

    <div class="card" id="sleepLiveCard" style="display:none;">
      <div class="row" style="justify-content:space-between;margin-bottom:8px;">
        <h2 style="margin:0;">Live Sleep &amp; Dream Terminal <span class="badge" id="sleepLiveBadge">IDLE</span></h2>
        <div class="row" style="gap:6px;">
          <button class="btn btn-sm" id="btnExpandArenaSleep" onclick="toggleArenaSleepExpand()" data-tip="Toggles between compact and tall Sleep terminal height.">⤢ Expand</button>
          <button class="btn btn-sm" onclick="openArenaSleepPopout()" data-tip="Opens the live Sleep & Dream stream in a separate resizable window.">↗ Pop Out Window</button>
          <button class="btn btn-sm" onclick="document.getElementById('sleepLiveCard').style.display='none'" data-tip="Hides the Sleep terminal card (does not stop Sleep if running).">Hide</button>
        </div>
      </div>
      <pre class="logbox mono" id="sleepLiveLog" style="max-height:260px;"></pre>
    </div>

    <div class="winner-banner" id="winnerBanner"></div>
    <div class="grid-kpi" id="kpiCards"></div>

    <!-- BIG TABBED CHART STAGE: CURRENT RUN -->
    <div class="card">
      <div class="chart-stage-header">
        <div>
          <h2 style="margin:0;">Current Run Progression <span class="info-dot" data-tip="Full-width checkpoint charts for the selected run. Switch tabs to inspect accuracy, wall-clock time, token cost, turns, speed, or per-task outcomes.">?</span></h2>
          <div class="chart-sub" id="runChartSub" style="margin:4px 0 0;"></div>
        </div>
        <div class="subtabs" id="runChartTabs">
          <button class="subtab-btn active" data-subtab="pass" onclick="switchRunChart('pass')" data-tip-title="Pass Rate (%)" data-tip="Percentage of held-out exam tasks that passed all verifier checks at each study checkpoint.">Pass Rate (%)</button>
          <button class="subtab-btn" data-subtab="time" onclick="switchRunChart('time')" data-tip-title="Total Exam Time" data-tip="Total wall-clock time spent across all exam tasks at each checkpoint. Lower is faster.">Total Time</button>
          <button class="subtab-btn" data-subtab="tokens" onclick="switchRunChart('tokens')" data-tip-title="Total Exam Tokens" data-tip="Total input + output tokens consumed across the entire exam at each checkpoint. Lower means cheaper & more concise.">Total Tokens</button>
          <button class="subtab-btn" data-subtab="turns" onclick="switchRunChart('turns')" data-tip-title="Avg Turns per Task" data-tip="Average LLM/tool interaction steps required per task. Fewer turns means less trial-and-error.">Avg Turns</button>
          <button class="subtab-btn" data-subtab="tps" onclick="switchRunChart('tps')" data-tip-title="Output Speed (TPS)" data-tip="Average generation throughput (output tokens/sec) from your LLM server during exams.">Speed (TPS)</button>
          <button class="subtab-btn" data-subtab="matrix" onclick="switchRunChart('matrix')" data-tip-title="Cycle Task Matrix" data-tip="Full grid of every exam task across cycles showing Pass (P), Compiled (C), or Fail (F) with solve times & tokens on hover.">Cycle Task Matrix</button>
        </div>
      </div>
      <div class="legend" id="runChartLegend">
        <span><i class="dot locira-bg"></i><span id="legLoc1">Locira Hermes</span></span>
        <span id="legOppWrap1"><i class="dot control-bg"></i><span id="legOpp1">Hermes Stock Brain</span></span>
      </div>
      <div id="runChartStage"></div>
      <div id="runMatrixStage" style="display:none; overflow-x:auto;">
        <table><thead><tr id="matrixHead"></tr></thead><tbody id="matrixBody"></tbody></table>
      </div>
    </div>

    <div class="card">
      <h2>Current Run — Arm Leaderboard <span class="info-dot" data-tip="Standings for the selected run at its latest exam checkpoint, including real-world time and token cost metrics.">?</span></h2>
      <div style="overflow-x:auto">
        <table>
          <thead>
            <tr>
              <th data-tip="Ranking by pass rate, then fewer turns, then faster time.">Rank</th>
              <th data-tip="Agent configuration (Locira memory vs Opponent/Stock Baseline).">Agent Arm</th>
              <th data-tip="Percentage of held-out exam tasks that compiled and passed all verifier checks.">Pass Rate <span class="info-dot">?</span></th>
              <th data-tip="Number of tasks passed out of total exam tasks.">Passed / Total</th>
              <th data-tip="Percentage-point change compared to Cycle 0 baseline (before study in this run).">Gain vs C0 <span class="info-dot">?</span></th>
              <th data-tip="Pass rate lead or deficit in percentage points compared to opponent/baseline.">Adv (Δ pp) <span class="info-dot">?</span></th>
              <th data-tip="Tasks this arm solved while the opponent failed.">H2H Wins <span class="info-dot">?</span></th>
              <th data-tip="Total wall-clock time across all exam tasks in the latest checkpoint.">Total Time <span class="info-dot">?</span></th>
              <th data-tip="Average wall-clock seconds spent per exam task.">Avg Time</th>
              <th data-tip="Total tokens (Input + Output) consumed across the entire latest exam.">Total Tokens <span class="info-dot">?</span></th>
              <th data-tip="Total exam tokens divided by number of solved tasks. Measures real cost per clean solution.">Tokens / Solved <span class="info-dot">?</span></th>
              <th data-tip="Average LLM/tool turns per exam task. Lower means more direct problem solving.">Avg Turns <span class="info-dot">?</span></th>
              <th data-tip="Average LLM output speed in tokens per second.">Avg TPS <span class="info-dot">?</span></th>
              <th data-tip="Share of prompt input tokens served from KV cache (Cache Read / (Input + Cache Read)).">Cache Hit % <span class="info-dot">?</span></th>
              <th data-tip="Number of exam tasks that hit the per-task wall-clock timeout limit.">Timeouts <span class="info-dot">?</span></th>
            </tr>
          </thead>
          <tbody id="armLeaderboardBody"></tbody>
        </table>
      </div>
    </div>
  </div>

  <!-- TAB 2: PER-TASK ANALYSIS -->
  <div class="tab-panel" id="tab-tasks">
    <div class="card">
      <div class="chart-stage-header">
        <div>
          <h2 style="margin:0;">Per-Task Breakdown (Latest Exam Cycle) <span class="info-dot" data-tip="Full-width comparison of every exam task so you can see exactly which problems consume the most tokens, time, and reasoning.">?</span></h2>
          <div class="chart-sub" id="taskChartSub" style="margin:4px 0 0;"></div>
        </div>
        <div class="row" style="gap:10px;">
          <span class="badge" id="taskBaselineBadge" style="display:none;" data-tip="In Locira-only runs, bars and deltas compare against the most recent Hermes Stock Brain run on the same track."></span>
          <select id="taskSortSelect" class="inline-select" onchange="setTaskSort(this.value)" data-tip-title="Sort Exam Tasks" data-tip="Reorders both the per-task chart bars and the breakdown table below.">
            <option value="default">Sort: Suite Order</option>
            <option value="tokens_desc">Sort: Highest Tokens</option>
            <option value="time_desc">Sort: Longest Time</option>
            <option value="turns_desc">Sort: Most Turns</option>
            <option value="savings_desc">Sort: Biggest Locira Savings</option>
          </select>
        </div>
      </div>
      <div class="row" style="justify-content:space-between; align-items:center; margin-bottom:10px; gap:12px;">
        <div class="subtabs" id="taskChartTabs">
          <button class="subtab-btn active" data-subtab="tokens" onclick="switchTaskChart('tokens')" data-tip-title="Tokens per Task" data-tip="Compares total tokens (Input + Output) spent on each task between Locira and Opponent/Stock.">Tokens per Task</button>
          <button class="subtab-btn" data-subtab="time" onclick="switchTaskChart('time')" data-tip-title="Time per Task" data-tip="Wall-clock seconds per task vs the Exam Time Limit line. Hover to see LLM generation vs tool/compiler overhead.">Time per Task</button>
          <button class="subtab-btn" data-subtab="anatomy" onclick="switchTaskChart('anatomy')" data-tip-title="Token Anatomy" data-tip="Breaks down each task's Locira token budget into Input Context, Reasoning/Thinking, and Visible Output.">Token Anatomy</button>
          <button class="subtab-btn" data-subtab="turns" onclick="switchTaskChart('turns')" data-tip-title="Turns per Task" data-tip="Agent turns (LLM + tool steps) needed for each task. Hover for tool call counts.">Turns per Task</button>
          <button class="subtab-btn" data-subtab="tps" onclick="switchTaskChart('tps')" data-tip-title="Speed (TPS)" data-tip="LLM output tokens/sec achieved on each task.">Speed (TPS)</button>
        </div>
        <div class="legend" id="taskChartLegend" style="margin-bottom:0;"></div>
      </div>
      <div id="taskChartStage"></div>
    </div>

    <div class="card">
      <h2>Per-Task Detailed Cost &amp; Outcome Table <span class="info-dot" data-tip="Complete per-task telemetry from the latest checkpoint. Hover status badges to read any compiler or verifier errors.">?</span></h2>
      <div style="overflow-x:auto">
        <table>
          <thead>
            <tr>
              <th data-tip="Unique task identifier in the benchmark suite.">Task ID</th>
              <th data-tip="Difficulty tier: T1 = basic, T2 = intermediate, T3 = hard multi-lemma.">Tier <span class="info-dot">?</span></th>
              <th data-tip="Which arm won this individual task (or TIE if both passed or both failed).">Winner</th>
              <th data-tip="Locira verification status: PASS, COMP (compiled only), or FAIL. Hover badge for error details.">Locira Status</th>
              <th data-tip="Total non-cached input + output tokens spent by Locira on this task.">L Total Tokens</th>
              <th data-tip="Breakdown: Input / Output (and Reasoning subset) tokens for Locira.">L In / Out / Reas <span class="info-dot">?</span></th>
              <th data-tip="Agent turns and tool invocations executed by Locira.">L Turns / Tools</th>
              <th data-tip="Total wall-clock time (plus LLM time + Tool/Verifier overhead).">L Time (LLM + Tool) <span class="info-dot">?</span></th>
              <th data-tip="Locira LLM output throughput on this task.">L TPS</th>
              <th id="thOppTaskStatus" data-tip="Opponent / Stock Baseline verification status.">Opp Status</th>
              <th data-tip="Opponent / Stock Baseline total tokens for this task.">O Total Tokens</th>
              <th data-tip="Opponent / Stock Baseline agent turns for this task.">O Turns</th>
              <th data-tip="Opponent / Stock Baseline wall-clock seconds for this task.">O Time</th>
              <th data-tip="Percentage token savings (green) or overhead (amber) of Locira vs Opponent/Stock on this task.">Token Δ % <span class="info-dot">?</span></th>
            </tr>
          </thead>
          <tbody id="perTaskBody"></tbody>
        </table>
      </div>
    </div>
  </div>

  <!-- TAB 3: CROSS-RUN PROGRESS -->
  <div class="tab-panel" id="tab-crossrun">
    <div class="card" id="crossRunBar" style="padding:14px 18px;">
      <div class="row" style="justify-content:space-between;">
        <div class="row" style="gap:8px;">
          <strong style="font-size:13.5px;text-transform:uppercase;letter-spacing:.04em;">Cross-Run Filter &amp; Selection</strong>
          <span class="info-dot" data-tip="Check or uncheck runs to customize which runs appear in the progression graphs below.">?</span>
        </div>
        <div class="row" style="gap:8px;">
          <button class="btn btn-sm" onclick="setAllGraphRuns(true)" data-tip="Includes all eligible runs in the cross-run charts.">Check All</button>
          <button class="btn btn-sm" onclick="setAllGraphRuns(false)" data-tip="Clears all runs from the cross-run charts.">Uncheck All</button>
          <button class="btn btn-sm" id="btnTrackFilter" onclick="toggleTrackFilter()" data-tip="Toggles between showing only runs from the active track or all tracks together.">Showing: Current Track Only</button>
        </div>
      </div>
      <div id="graphRunChecks" class="row" style="margin-top:10px;gap:8px;flex-wrap:wrap;"></div>
    </div>

    <!-- BIG TABBED CHART STAGE: CROSS-RUN -->
    <div class="card" id="crossRunStageCard">
      <div class="chart-stage-header">
        <div>
          <h2 style="margin:0;">Progression Across Runs <span class="info-dot" data-tip="Tracks whether persistent memory and Sleep consolidation improve real-world accuracy, speed, and token efficiency across consecutive runs.">?</span></h2>
          <div class="chart-sub" id="crossChartSub" style="margin:4px 0 0;"></div>
        </div>
        <div class="row" style="gap:8px;">
          <button class="btn btn-sm" id="btnFrontierToggle" style="display:none;" onclick="toggleFrontierX()" data-tip-title="Toggle Frontier X-Axis" data-tip="Switches the horizontal cost axis between Total Exam Tokens and Total Exam Time.">X-Axis: Total Tokens</button>
          <div class="subtabs" id="crossChartTabs">
            <button class="subtab-btn active" data-subtab="pass" onclick="switchCrossChart('pass')" data-tip="Latest exam pass rate (%) achieved in each run.">Pass Rate (%)</button>
            <button class="subtab-btn" data-subtab="time" onclick="switchCrossChart('time')" data-tip="Total exam wall-clock time across each run. Lower means faster real-world completion.">Total Exam Time</button>
            <button class="subtab-btn" data-subtab="tokens" onclick="switchCrossChart('tokens')" data-tip="Total exam tokens consumed in each run. Lower means lower API/compute cost.">Total Exam Tokens</button>
            <button class="subtab-btn" data-subtab="tok_solved" onclick="switchCrossChart('tok_solved')" data-tip="Total exam tokens divided by solved tasks in each run. True cost per solved problem.">Tokens / Solved</button>
            <button class="subtab-btn" data-subtab="turns" onclick="switchCrossChart('turns')" data-tip="Average agent turns per task across runs. Lower means recalled tactics reduce trial-and-error.">Avg Turns</button>
            <button class="subtab-btn" data-subtab="frontier" onclick="switchCrossChart('frontier')" data-tip-title="Accuracy vs Cost Frontier" data-tip="2D Pareto scatter plot (inspired by Artificial Analysis): top-left is the sweet spot (highest accuracy at lowest token/time cost).">Accuracy vs Cost Frontier</button>
          </div>
        </div>
      </div>
      <div class="legend" id="crossChartLegend">
        <span><i class="dot locira-bg"></i><span id="legLoc2">Locira Hermes</span></span>
        <span id="legOppWrap2"><i class="dot control-bg"></i><span id="legOpp2">Hermes Stock Brain</span></span>
      </div>
      <div id="crossChartStage"></div>
    </div>

    <div class="card" id="allRunsCard">
      <div class="row" style="justify-content:space-between; margin-bottom:10px;">
        <h2 style="margin:0;">All Runs Timeline &amp; Leaderboard <span class="info-dot" data-tip="Click any run row to load its full metrics, task breakdowns, and logs across all tabs.">?</span></h2>
        <select id="runSortSelect" class="inline-select" onchange="setRunOrder(this.value)" data-tip="Choose how runs are sorted in the table below.">
          <option value="chrono">Order: Chronological (#1 → #N)</option>
          <option value="delta">Order: Best Δ pp</option>
          <option value="time">Order: Fastest Total Time</option>
          <option value="tokens">Order: Fewest Total Tokens</option>
        </select>
      </div>
      <div style="overflow-x:auto">
        <table>
          <thead>
            <tr>
              <th data-tip="Include or exclude this run in Cross-Run charts.">Graph</th>
              <th data-tip="Sequential run counter.">Run #</th>
              <th data-tip="Timestamped run folder identifier. Click row to inspect.">Run ID</th>
              <th data-tip="Locira brain profile used for this run.">Brain</th>
              <th data-tip="Opponent memory mode (hermes-stock, none, or skip).">Opponent</th>
              <th data-tip="Run lifecycle state (completed, running, stopped, interrupted).">Status</th>
              <th data-tip="Latest exam cycle checkpoint reached.">Cycles</th>
              <th data-tip="Latest exam pass rate for Locira.">Locira %</th>
              <th data-tip="Latest exam pass rate for Opponent (— if skipped).">Opp %</th>
              <th data-tip="Locira pass rate minus Opponent pass rate in percentage points.">Δ pp <span class="info-dot">?</span></th>
              <th data-tip="Total exam wall-clock time (Locira / Opponent).">Total Time (L/O) <span class="info-dot">?</span></th>
              <th data-tip="Total exam tokens consumed (Locira / Opponent).">Total Tokens (L/O) <span class="info-dot">?</span></th>
              <th data-tip="Average turns per task (Locira / Opponent).">Avg Turns (L/O)</th>
              <th data-tip="Overall run winner on the latest checkpoint.">Winner</th>
              <th data-tip="Solo task wins: Locira - Opponent - Ties.">H2H (L-O-T) <span class="info-dot">?</span></th>
            </tr>
          </thead>
          <tbody id="allRunsBody"></tbody>
        </table>
      </div>
    </div>
  </div>

  <!-- TAB 4: HEAD-TO-HEAD & EFFICIENCY -->
  <div class="tab-panel" id="tab-h2h">
    <div class="grid-2">
      <div class="card">
        <h2>Real-World Comparison Bars <span class="info-dot" data-tip="Visual comparison of key real-world metrics (accuracy, wall-clock time, token budget, speed, cache reuse, and reasoning share).">?</span></h2>
        <div id="h2hVisualBars"></div>
      </div>
      <div class="card">
        <h2>Difficulty Tier Breakdown <span class="info-dot" data-tip="Exam tasks grouped by difficulty tier, showing pass rate, average solve time, and average tokens per task.">?</span></h2>
        <div id="tierBars"></div>
      </div>
    </div>

    <div class="card">
      <h2>Head-to-Head Summary Scorecard <span class="info-dot" data-tip="Complete side-by-side breakdown of accuracy, token anatomy, cache hit rate, timing, turns, and speed. Hover any metric name for details.">?</span></h2>
      <div style="overflow-x:auto">
        <table>
          <thead>
            <tr>
              <th>Metric</th>
              <th id="thLocSummary">Locira Hermes</th>
              <th id="thOppSummary">Opponent</th>
              <th>Δ / Advantage</th>
            </tr>
          </thead>
          <tbody id="h2hSummaryBody"></tbody>
        </table>
      </div>
    </div>
  </div>

  <!-- TAB 5: LOCIRA BRAIN & LOGS -->
  <div class="tab-panel" id="tab-brain">
    <div class="grid-4" id="brainKpis"></div>

    <div class="card">
      <div class="chart-stage-header">
        <div>
          <h2 style="margin:0;">Brain Activity, Practice Costs &amp; Logs <span class="info-dot" data-tip="Switch between Practice Cycle token costs & history, autonomous curiosity discoveries, and the live run log.">?</span></h2>
          <div class="chart-sub" id="brainSubDesc" style="margin:4px 0 0;"></div>
        </div>
        <div class="subtabs" id="brainSubTabs">
          <button class="subtab-btn active" data-subtab="practice" onclick="switchBrainSubTab('practice')" data-tip="Shows deliberate-practice token cost per cycle and outcome history.">Practice History &amp; Cost</button>
          <button class="subtab-btn" data-subtab="discoveries" onclick="switchBrainSubTab('discoveries')" data-tip="Mechanistic principles and pitfalls discovered autonomously via Locira curiosity pokes.">Self-Researched Discoveries</button>
          <button class="subtab-btn" data-subtab="logs" onclick="switchBrainSubTab('logs')" data-tip="Live tail of the run orchestrator log with copy support.">Live Run Log</button>
        </div>
      </div>

      <div id="brainPane-practice">
        <div class="legend" style="margin-bottom:8px;">
          <span><i class="dot locira-bg"></i>Locira Practice Tokens</span>
          <span id="legOppPracticeWrap"><i class="dot control-bg"></i><span id="legOppPractice">Opponent Practice Tokens</span></span>
        </div>
        <div id="practiceChartStage" style="margin-bottom:16px;"></div>
        <div style="overflow-x:auto">
          <table>
            <thead>
              <tr>
                <th data-tip="Practice cycle index within this run.">Cycle</th>
                <th data-tip="Deliberate-practice task studied between exams.">Practice Task</th>
                <th data-tip="Whether Locira solved the practice task.">Locira</th>
                <th data-tip="Whether Opponent solved the practice task.">Opponent</th>
                <th data-tip="Total tokens and turns Locira used while practicing.">L Tokens / Turns</th>
                <th data-tip="Total tokens and turns Opponent used while practicing.">O Tokens / Turns</th>
                <th data-tip="How Locira recorded feedback or consolidated sleep after the cycle.">Feedback</th>
              </tr>
            </thead>
            <tbody id="studyBody"></tbody>
          </table>
        </div>
      </div>

      <div id="brainPane-discoveries" style="display:none;">
        <ul id="discList" style="margin:0;padding-left:20px;display:grid;gap:10px;font-size:13.5px;"></ul>
      </div>

      <div id="brainPane-logs" style="display:none;">
        <div class="row" style="justify-content:space-between; margin-bottom:10px;">
          <span class="muted" style="font-size:12.5px;">Showing the latest 80 lines of the selected run log.</span>
          <button class="btn btn-sm" onclick="copyRunLog()" data-tip="Copies the displayed run log text to your clipboard.">Copy Log</button>
        </div>
        <pre class="logbox mono" id="logBox"></pre>
      </div>
    </div>
  </div>
</div>
<div id="uiTooltip"></div>

<script>
let DATA = __BOOTSTRAP_JSON__;
let SELECTED_RUN_ID = (DATA.state && DATA.state.run_id) || "";
let USER_PINNED_RUN = false;
let GRAPH_EXCLUDED = (() => {
  try {
    return new Set(JSON.parse(localStorage.getItem("arena_graph_excluded_v1") || "[]"));
  } catch (_) {
    return new Set();
  }
})();
let LAUNCHER_COLLAPSED = (() => {
  try {
    return localStorage.getItem("arena_launcher_collapsed_v1") === "1";
  } catch (_) {
    return false;
  }
})();
let ACTIVE_TAB = "overview";
let RUN_CHART_TAB = "pass";
let TASK_CHART_TAB = "tokens";
let TASK_SORT_BY = "default";
let CROSS_CHART_TAB = "pass";
let FRONTIER_X_METRIC = "tokens";
let BRAIN_SUB_TAB = "practice";
let RUN_ORDER = "chrono";
let TRACK_FILTER_ONLY = true;
let CHART_SEQ = 0;
let CURRENT_TIP_TARGET = null;

function saveGraphFilter() {
  try {
    localStorage.setItem("arena_graph_excluded_v1", JSON.stringify([...GRAPH_EXCLUDED]));
  } catch (_) {}
}

function toggleLauncher() {
  LAUNCHER_COLLAPSED = !LAUNCHER_COLLAPSED;
  try {
    localStorage.setItem("arena_launcher_collapsed_v1", LAUNCHER_COLLAPSED ? "1" : "0");
  } catch (_) {}
  applyLauncherState();
}

function applyLauncherState() {
  const body = document.getElementById("launcherBody");
  const btn = document.getElementById("btnToggleLauncher");
  const sum = document.getElementById("launcherSummary");
  if (body) body.style.display = LAUNCHER_COLLAPSED ? "none" : "block";
  if (btn) btn.textContent = LAUNCHER_COLLAPSED ? "▸ Expand" : "▾ Collapse";
  if (sum) {
    const ag = (document.getElementById("inAgent") || {}).value || (DATA.state && DATA.state.agent) || "hermes";
    const tr = (document.getElementById("inTrack") || {}).value || (DATA.state && DATA.state.track) || "-";
    const br = (document.getElementById("inBrain") || {}).value || (DATA.state && DATA.state.brain_profile) || "main";
    const md = (document.getElementById("inModel") || {}).value || (DATA.state && DATA.state.model) || "-";
    const op = (document.getElementById("inCtlMem") || {}).value || (DATA.state && DATA.state.control_memory) || "hermes-stock";
    sum.textContent = `${ag} · ${tr} · brain:${br} · ${md} · opp:${op}`;
    sum.style.display = LAUNCHER_COLLAPSED ? "inline-flex" : "none";
  }
}

function toggleGraphRun(runId, checked) {
  if (checked) GRAPH_EXCLUDED.delete(runId);
  else GRAPH_EXCLUDED.add(runId);
  saveGraphFilter();
  render();
}

function setAllGraphRuns(checked) {
  const ids = window._ELIGIBLE_GRAPH_RUN_IDS || [];
  ids.forEach(id => {
    if (checked) GRAPH_EXCLUDED.delete(id);
    else GRAPH_EXCLUDED.add(id);
  });
  saveGraphFilter();
  render();
}

function jumpToLiveRun() {
  USER_PINNED_RUN = false;
  SELECTED_RUN_ID = DATA.active_run_id || "";
  refresh();
}

async function openBrainViewer(ev) {
  if (ev) ev.preventDefault();
  const st = DATA.state || {};
  const brainEl = document.getElementById("inBrain");
  const trackEl = document.getElementById("inTrack");
  const brain_profile = (st.brain_profile && st.brain_profile !== "fresh")
    ? st.brain_profile
    : (brainEl ? brainEl.value : "lean4-v2");
  const track = st.track || (trackEl ? trackEl.value : "lean4");
  const win = window.open("about:blank", "_blank");
  try {
    const r = await fetch('/api/brain-ui/open', {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({ brain_profile, track })
    });
    const res = await r.json();
    if (res && res.ok) {
      const targetUrl = res.url || "http://127.0.0.1:8791/";
      if (win) win.location.href = targetUrl;
      else window.open(targetUrl, "_blank", "noopener");
      return false;
    }
    if (win) win.close();
    const msg = document.getElementById("ctrlMsg");
    if (msg) msg.textContent = "Brain Viewer error: " + ((res && res.error) || (res && res.message) || "unavailable");
  } catch (err) {
    if (win) win.close();
    const msg = document.getElementById("ctrlMsg");
    if (msg) msg.textContent = "Brain Viewer error: " + err;
  }
  return false;
}

function esc(s) {
  return String(s ?? "").replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;").replace(/"/g,"&quot;");
}
function fmtNum(n) { return Number(n || 0).toLocaleString(); }
function pct(a, b) { return b > 0 ? ((a / b) * 100).toFixed(1) : "0.0"; }
function infoTip(msg) { return `<span class="info-dot" data-tip="${esc(msg)}">?</span>`; }

function fmtTok(n) {
  const v = Number(n || 0);
  if (!Number.isFinite(v) || v <= 0) return "0";
  if (v >= 1e6) return (v / 1e6).toFixed(2) + "M";
  if (v >= 1e4) return (v / 1e3).toFixed(1) + "k";
  if (v >= 1e3) return (v / 1e3).toFixed(2) + "k";
  return String(Math.round(v));
}

function fmtTime(sec) {
  const s = Number(sec || 0);
  if (!Number.isFinite(s) || s <= 0) return "0s";
  if (s < 60) return s.toFixed(1) + "s";
  const m = Math.floor(s / 60);
  const rem = Math.round(s % 60);
  if (m < 60) return `${m}m ${String(rem).padStart(2, "0")}s`;
  const h = Math.floor(m / 60);
  const rm = m % 60;
  return `${h}h ${String(rm).padStart(2, "0")}m`;
}

function fmtTimeAxis(sec) {
  const s = Number(sec || 0);
  if (s >= 3600) return (s / 3600).toFixed(1) + "h";
  if (s >= 120) return Math.round(s / 60) + "m";
  return Math.round(s) + "s";
}

function fmtDeltaPct(cur, base, lowerIsBetter = true) {
  const c = Number(cur || 0), b = Number(base || 0);
  if (!b || !Number.isFinite(c) || !Number.isFinite(b)) return { text: "—", cls: "muted" };
  const p = ((c - b) / b) * 100;
  if (Math.abs(p) < 0.05) return { text: "0.0% (tied)", cls: "muted" };
  const sign = p > 0 ? "+" : "";
  const good = lowerIsBetter ? (p < 0) : (p > 0);
  return {
    text: `${sign}${p.toFixed(1)}% ${lowerIsBetter ? (p < 0 ? "fewer/faster" : "more/slower") : (p > 0 ? "higher" : "lower")}`,
    cls: good ? "locira" : "control",
  };
}

function calcArmStats(arm) {
  const a = arm || {};
  const tasks = Array.isArray(a.tasks) ? a.tasks : [];
  const passed = Number(a.passed || 0);
  const total = Number(a.total || tasks.length || 0);
  const compiled = Number(a.compiled || 0);
  const pass_rate = Number(a.pass_rate || 0);

  let inTok = Number(a.input_tokens || 0);
  let outTok = Number(a.output_tokens || 0);
  let reasTok = Number(a.reasoning_tokens || 0);
  let cacheTok = Number(a.cache_read_tokens || 0);
  let totTok = Number(a.total_tokens || 0);
  let totTime = Number(a.total_elapsed_s || 0);
  let llmTime = 0;
  let timeouts = 0;
  let totTurns = Number(a.total_turns || 0);
  let totTools = Number(a.total_tool_calls || 0);

  tasks.forEach(t => {
    if (!t) return;
    llmTime += Number(t.llm_duration_s != null ? t.llm_duration_s : (t.elapsed_s || 0));
    if (t.timed_out) timeouts += 1;
  });
  if (!totTok && (inTok || outTok)) totTok = inTok + outTok;
  const visOutTok = Math.max(0, outTok - reasTok);
  const toolOverhead = Math.max(0, totTime - llmTime);
  const tokensPerSolved = passed > 0 && totTok > 0 ? totTok / passed : 0;
  const timePerSolved = passed > 0 && totTime > 0 ? totTime / passed : 0;
  const reasoningShare = outTok > 0 ? (reasTok / outTok) * 100 : 0;
  const cacheHitPct = (inTok + cacheTok) > 0 ? (cacheTok / (inTok + cacheTok)) * 100 : 0;

  return {
    passed, total, compiled, pass_rate,
    input_tokens: inTok,
    output_tokens: outTok,
    reasoning_tokens: reasTok,
    visible_output_tokens: visOutTok,
    cache_read_tokens: cacheTok,
    total_tokens: totTok,
    avg_tokens_per_task: Number(a.avg_tokens_per_task || (total > 0 ? totTok / total : 0)),
    total_elapsed_s: totTime,
    avg_elapsed_s: Number(a.avg_elapsed_s || (total > 0 ? totTime / total : 0)),
    total_llm_s: llmTime,
    tool_overhead_s: toolOverhead,
    tokens_per_solved: tokensPerSolved,
    time_per_solved: timePerSolved,
    reasoning_share_pct: reasoningShare,
    cache_hit_pct: cacheHitPct,
    timeouts,
    total_turns: totTurns,
    avg_turns: Number(a.avg_turns || (total > 0 ? totTurns / total : 0)),
    total_tool_calls: totTools,
    avg_tool_calls: Number(a.avg_tool_calls || (total > 0 ? totTools / total : 0)),
    avg_output_tps: Number(a.avg_output_tps || 0),
    peak_output_tps: Number(a.peak_output_tps || 0),
    by_tier: a.by_tier || {},
    tasks,
  };
}

function switchTab(tab) {
  ACTIVE_TAB = tab;
  document.querySelectorAll(".tab-btn").forEach(b => b.classList.toggle("active", b.dataset.tab === tab));
  document.querySelectorAll(".tab-panel").forEach(p => p.classList.toggle("active", p.id === "tab-" + tab));
}

function switchRunChart(sub) {
  RUN_CHART_TAB = sub;
  render();
}
function switchTaskChart(sub) {
  TASK_CHART_TAB = sub;
  render();
}
function setTaskSort(val) {
  TASK_SORT_BY = val || "default";
  render();
}
function switchCrossChart(sub) {
  CROSS_CHART_TAB = sub;
  render();
}
function toggleFrontierX() {
  FRONTIER_X_METRIC = FRONTIER_X_METRIC === "tokens" ? "time" : "tokens";
  render();
}
function switchBrainSubTab(sub) {
  BRAIN_SUB_TAB = sub;
  render();
}
function setRunOrder(val) {
  RUN_ORDER = val || "chrono";
  render();
}
function toggleTrackFilter() {
  TRACK_FILTER_ONLY = !TRACK_FILTER_ONLY;
  render();
}
function copyRunLog() {
  const txt = (document.getElementById("logBox") || {}).textContent || "";
  if (navigator.clipboard) navigator.clipboard.writeText(txt);
}

(function initTooltips() {
  const box = () => document.getElementById("uiTooltip");
  function positionTip(e) {
    const el = box();
    if (!el || el.style.display === "none") return;
    const pad = 14;
    const r = el.getBoundingClientRect();
    let x = e.clientX + 16;
    let y = e.clientY + 16;
    if (x + r.width + pad > window.innerWidth) x = Math.max(pad, e.clientX - r.width - 16);
    if (y + r.height + pad > window.innerHeight) y = Math.max(pad, e.clientY - r.height - 16);
    el.style.left = x + "px";
    el.style.top = y + "px";
  }
  document.addEventListener("mouseover", e => {
    const t = e.target.closest("[data-chart-tip], [data-tip]");
    const el = box();
    if (!t || !el) return;
    CURRENT_TIP_TARGET = t;
    const cRaw = t.getAttribute("data-chart-tip");
    if (cRaw) {
      try {
        const d = JSON.parse(cRaw);
        let rows = `<div class="tt-title">${esc(d.title || "")}</div>`;
        if (Array.isArray(d.rows) && d.rows.length) {
          d.rows.forEach(r => {
            const cls = r.cls ? ` class="${esc(r.cls)}"` : "";
            rows += `<div class="tt-row"><span${cls}>${esc(r.label)}</span><strong>${esc(r.val)}</strong></div>`;
          });
        } else {
          if (d.locVal !== null && d.locVal !== undefined) {
            rows += `<div class="tt-row"><span class="locira">● ${esc(d.locLabel || "Locira")}</span><strong>${esc(d.locVal)}</strong></div>`;
          }
          if (d.ctlVal !== null && d.ctlVal !== undefined) {
            rows += `<div class="tt-row"><span class="control">● ${esc(d.ctlLabel || "Opponent")}</span><strong>${esc(d.ctlVal)}</strong></div>`;
          }
        }
        if (d.cmp) rows += `<div class="tt-cmp">${esc(d.cmp)}</div>`;
        if (d.note) rows += `<div class="tt-note">${esc(d.note)}</div>`;
        el.innerHTML = rows;
      } catch (_) {
        el.textContent = cRaw;
      }
    } else {
      const ttTitle = t.getAttribute("data-tip-title");
      const tipTxt = t.getAttribute("data-tip") || "";
      el.innerHTML = (ttTitle ? `<div class="tt-title">${esc(ttTitle)}</div>` : "") +
        `<div class="tt-note" style="margin-top:0;color:#e2e8f0;font-size:12.5px;">${esc(tipTxt)}</div>`;
    }
    el.style.display = "block";
    positionTip(e);
  });
  document.addEventListener("mousemove", positionTip);
  document.addEventListener("mouseout", e => {
    const t = e.target.closest("[data-chart-tip], [data-tip]");
    const el = box();
    if (!t || !el) return;
    if (e.relatedTarget && t.contains(e.relatedTarget)) return;
    if (CURRENT_TIP_TARGET === t) CURRENT_TIP_TARGET = null;
    el.style.display = "none";
  });
})();

/* 1. Full-width Line / Area Chart (1200 x 420) */
function svgLineChart(opts) {
  const {
    points, xLabelFn, yLocFn, yCtlFn, unit = "", yFmtFn = null, maxOverride = null,
    ctlName = "Opponent", higherIsBetter = true, explain = "", tipMetaFn = null, refLine = null
  } = opts;
  if (!points || !points.length) {
    return '<div class="muted" style="padding:48px;text-align:center;font-size:13.5px;">Waiting for exam checkpoint data...</div>';
  }
  const w = 1200, h = 420, pl = 74, pr = 96, pt = 28, pb = 48;
  const pw = w - pl - pr, ph = h - pt - pb;
  const fmtV = v => yFmtFn ? yFmtFn(v) : `${Number.isInteger(v) ? v : Number(v).toFixed(1)}${unit}`;
  const locVals = points.map(p => Number(yLocFn(p) ?? 0));
  const ctlRaw = yCtlFn ? points.map(p => yCtlFn(p)) : points.map(() => null);
  const hasCtl = ctlRaw.some(v => v !== null && v !== undefined && !Number.isNaN(Number(v)));
  const hasRef = refLine && refLine.value !== null && refLine.value !== undefined && !Number.isNaN(Number(refLine.value)) && Number(refLine.value) > 0;
  const allVals = [...locVals, ...ctlRaw.filter(v => v !== null && v !== undefined && !Number.isNaN(Number(v))).map(Number)];
  if (hasRef) allVals.push(Number(refLine.value));
  const maxY = maxOverride || Math.max(5, Math.ceil(Math.max(...allVals, 1) * 1.15));
  const xOf = i => points.length === 1 ? pl + pw / 2 : pl + (i / (points.length - 1)) * pw;
  const yOf = v => pt + ph - (Math.max(0, Math.min(maxY, v)) / maxY) * ph;
  const gradId = "locArea_" + (++CHART_SEQ);

  let out = [
    `<defs><linearGradient id="${gradId}" x1="0" y1="0" x2="0" y2="1">` +
    `<stop offset="0%" stop-color="#10b981" stop-opacity="0.22"/>` +
    `<stop offset="100%" stop-color="#10b981" stop-opacity="0.01"/></linearGradient></defs>`
  ];

  const ticks = 4;
  for (let i = 0; i <= ticks; i++) {
    const gv = (maxY * i) / ticks;
    const yy = yOf(gv);
    out.push(`<line x1="${pl}" y1="${yy.toFixed(1)}" x2="${w-pr}" y2="${yy.toFixed(1)}" stroke="#1b263b" stroke-width="1" stroke-dasharray="4 5"/>`);
    out.push(`<text x="${pl-12}" y="${(yy+4).toFixed(1)}" text-anchor="end" fill="#94a3b8" font-size="12.5">${esc(fmtV(gv))}</text>`);
  }

  const xStep = points.length > 14 ? Math.ceil(points.length / 12) : 1;
  points.forEach((p, i) => {
    if (i % xStep === 0 || i === points.length - 1) {
      out.push(`<text x="${xOf(i).toFixed(1)}" y="${h-16}" text-anchor="middle" fill="#cbd5e1" font-size="12.5" font-weight="600">${esc(xLabelFn(p))}</text>`);
    }
  });

  let refY = null;
  if (hasRef) {
    refY = yOf(Number(refLine.value));
    out.push(`<line x1="${pl}" y1="${refY.toFixed(1)}" x2="${w-pr}" y2="${refY.toFixed(1)}" stroke="#f59e0b" stroke-width="2" stroke-dasharray="7 5" opacity="0.88"/>`);
  }

  const locPts = points.map((p, i) => [xOf(i), yOf(locVals[i]), locVals[i]]);
  if (locPts.length >= 2) {
    const areaD = `M ${locPts[0][0].toFixed(1)},${(pt+ph).toFixed(1)} ` +
      locPts.map(p => `L ${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(" ") +
      ` L ${locPts[locPts.length-1][0].toFixed(1)},${(pt+ph).toFixed(1)} Z`;
    out.push(`<path d="${areaD}" fill="url(#${gradId})"/>`);
  }

  let lastCtl = null;
  if (hasCtl) {
    const ctlSegs = [];
    let cur = [];
    points.forEach((p, i) => {
      const v = ctlRaw[i];
      if (v !== null && v !== undefined && !Number.isNaN(Number(v))) {
        const ptItem = [xOf(i), yOf(Number(v)), Number(v)];
        cur.push(ptItem);
        lastCtl = ptItem;
      } else if (cur.length) {
        ctlSegs.push(cur);
        cur = [];
      }
    });
    if (cur.length) ctlSegs.push(cur);
    ctlSegs.forEach(seg => {
      if (seg.length >= 2) {
        out.push(`<polyline fill="none" stroke="#f59e0b" stroke-width="2.8" stroke-linecap="round" stroke-linejoin="round" points="${seg.map(p=>p[0].toFixed(1)+","+p[1].toFixed(1)).join(" ")}"/>`);
      }
      seg.forEach(([x,y]) => {
        out.push(`<circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="5" fill="#f59e0b" stroke="#070b13" stroke-width="2"/>`);
      });
    });
  }

  if (locPts.length >= 2) {
    out.push(`<polyline fill="none" stroke="#10b981" stroke-width="3.4" stroke-linecap="round" stroke-linejoin="round" points="${locPts.map(p=>p[0].toFixed(1)+","+p[1].toFixed(1)).join(" ")}"/>`);
  }
  locPts.forEach(([x,y,val], idx) => {
    const cv = ctlRaw[idx];
    if (cv !== null && cv !== undefined && !Number.isNaN(Number(cv)) && Math.abs(y - yOf(Number(cv))) < 5) {
      out.push(`<circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="8.5" fill="none" stroke="#f59e0b" stroke-width="2.2" opacity="0.95"/>`);
    }
    out.push(`<circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="5.5" fill="#10b981" stroke="#070b13" stroke-width="2"/>`);
    if (points.length <= 8 && idx < points.length - 1) {
      out.push(`<text x="${x.toFixed(1)}" y="${Math.max(pt+12, y-11).toFixed(1)}" text-anchor="middle" fill="#6ee7b7" font-size="11.5" font-weight="650">${esc(fmtV(val))}</text>`);
    }
  });

  const lastLoc = locPts[locPts.length - 1];
  let locLblY = Math.max(pt + 12, Math.min(pt + ph - 4, lastLoc[1] + 4));
  const secondary = lastCtl ? { x: lastCtl[0] + 10, y: lastCtl[1], text: fmtV(lastCtl[2]) }
    : (refY !== null ? { x: w - pr + 8, y: refY, text: refLine.label || fmtV(refLine.value) } : null);

  if (secondary) {
    let secLblY = Math.max(pt + 12, Math.min(pt + ph - 4, secondary.y + 4));
    if (Math.abs((lastLoc[0] + 10) - secondary.x) < 60 && Math.abs(locLblY - secLblY) < 16) {
      if (lastLoc[1] <= secondary.y) {
        locLblY = Math.max(pt + 12, locLblY - 9);
        secLblY = Math.min(pt + ph, secLblY + 9);
      } else {
        secLblY = Math.max(pt + 12, secLblY - 9);
        locLblY = Math.min(pt + ph, locLblY + 9);
      }
    }
    out.push(`<text x="${secondary.x.toFixed(1)}" y="${secLblY.toFixed(1)}" fill="#fbbf24" font-size="12.5" font-weight="700">${esc(secondary.text)}</text>`);
  }
  out.push(`<text x="${(lastLoc[0]+10).toFixed(1)}" y="${locLblY.toFixed(1)}" fill="#34d399" font-size="13" font-weight="750">${esc(fmtV(lastLoc[2]))}</text>`);

  const slotW = points.length === 1 ? pw : pw / (points.length - 1);
  points.forEach((p, i) => {
    const cx = xOf(i);
    const rx = Math.max(pl, cx - slotW / 2);
    const rw = Math.min(w - pr, cx + slotW / 2) - rx;
    const lv = locVals[i];
    const cv = ctlRaw[i] !== null && ctlRaw[i] !== undefined && !Number.isNaN(Number(ctlRaw[i])) ? Number(ctlRaw[i]) : null;
    const effCtl = cv !== null ? cv : (hasRef ? Number(refLine.value) : null);
    const effCtlLabel = cv !== null ? ctlName : (hasRef ? (refLine.sublabel || "Hermes Stock Baseline") : ctlName);
    const meta = tipMetaFn ? tipMetaFn(p, lv, cv) : {};
    let cmp = meta.cmp || "";
    if (!cmp && effCtl !== null && effCtl > 0) {
      const diff = lv - effCtl;
      if (Math.abs(diff) < 0.05) cmp = `Tied with ${effCtlLabel}`;
      else if (higherIsBetter) cmp = diff > 0 ? `Locira ahead by +${fmtV(diff)}` : `${effCtlLabel} ahead by +${fmtV(Math.abs(diff))}`;
      else cmp = diff < 0 ? `Locira saved ${fmtV(Math.abs(diff))} (${((Math.abs(diff)/effCtl)*100).toFixed(1)}%)` : `${effCtlLabel} lower by ${fmtV(diff)}`;
    }
    const tipObj = {
      title: meta.title || xLabelFn(p),
      rows: meta.rows || null,
      locLabel: meta.locLabel || "Locira",
      locVal: meta.locVal || fmtV(lv),
      ctlLabel: effCtlLabel,
      ctlVal: cv !== null ? (meta.ctlVal || fmtV(cv)) : (hasRef ? (meta.refVal || fmtV(refLine.value)) : null),
      cmp,
      note: meta.note || explain,
    };
    out.push(
      `<g class="hover-col" data-chart-tip="${esc(JSON.stringify(tipObj))}">` +
      `<line class="hover-guide" x1="${cx.toFixed(1)}" y1="${pt}" x2="${cx.toFixed(1)}" y2="${pt+ph}" stroke="rgba(148,163,184,0.45)" stroke-width="1.6"/>` +
      `<rect x="${rx.toFixed(1)}" y="${pt}" width="${Math.max(16, rw).toFixed(1)}" height="${ph}" fill="transparent"/>` +
      `</g>`
    );
  });

  return `<svg class="chart-svg" viewBox="0 0 ${w} ${h}">${out.join("")}</svg>`;
}

/* 2. Full-width Grouped Bar Chart (1200 x 440) */
function svgGroupedBarChart(opts) {
  const {
    items, labelFn, locValFn, ctlValFn, yFmtFn, valFmtFn = null,
    ctlName = "Opponent", higherIsBetter = false, limitLine = null,
    tipMetaFn = null, explain = ""
  } = opts;
  if (!items || !items.length) {
    return '<div class="muted" style="padding:48px;text-align:center;font-size:13.5px;">Waiting for per-task data...</div>';
  }
  const w = 1200, h = 440, pl = 74, pr = 36, pt = 30, pb = 112;
  const pw = w - pl - pr, ph = h - pt - pb;
  const fmtY = v => yFmtFn ? yFmtFn(v) : String(v);
  const fmtB = v => valFmtFn ? valFmtFn(v) : fmtY(v);

  const locVals = items.map(it => Number(locValFn(it) || 0));
  const ctlRaw = ctlValFn ? items.map(it => ctlValFn(it)) : items.map(() => null);
  const hasCtl = ctlRaw.some(v => v !== null && v !== undefined && !Number.isNaN(Number(v)));
  const allVals = [...locVals, ...ctlRaw.filter(v => v !== null && v !== undefined && !Number.isNaN(Number(v))).map(Number)];
  if (limitLine && limitLine.value > 0) allVals.push(Number(limitLine.value));
  const maxY = Math.max(5, Math.ceil(Math.max(...allVals, 1) * 1.15));
  const yOf = v => pt + ph - (Math.max(0, Math.min(maxY, v)) / maxY) * ph;

  let out = [];
  for (let i = 0; i <= 4; i++) {
    const gv = (maxY * i) / 4;
    const yy = yOf(gv);
    out.push(`<line x1="${pl}" y1="${yy.toFixed(1)}" x2="${w-pr}" y2="${yy.toFixed(1)}" stroke="#1b263b" stroke-width="1" stroke-dasharray="4 5"/>`);
    out.push(`<text x="${pl-12}" y="${(yy+4).toFixed(1)}" text-anchor="end" fill="#94a3b8" font-size="12.5">${esc(fmtY(gv))}</text>`);
  }

  if (limitLine && limitLine.value > 0) {
    const ly = yOf(Number(limitLine.value));
    out.push(`<line x1="${pl}" y1="${ly.toFixed(1)}" x2="${w-pr}" y2="${ly.toFixed(1)}" stroke="#ef4444" stroke-width="1.8" stroke-dasharray="6 4" opacity="0.85"/>`);
    out.push(`<text x="${w-pr-4}" y="${(ly-6).toFixed(1)}" text-anchor="end" fill="#fca5a5" font-size="11.5" font-weight="700">${esc(limitLine.label || fmtY(limitLine.value))}</text>`);
  }

  const slotW = pw / items.length;
  items.forEach((it, i) => {
    const gx = pl + i * slotW;
    const cx = gx + slotW / 2;
    const lv = locVals[i];
    const cv = ctlRaw[i] !== null && ctlRaw[i] !== undefined && !Number.isNaN(Number(ctlRaw[i])) ? Number(ctlRaw[i]) : null;
    const barW = hasCtl ? Math.min(34, Math.max(10, slotW * 0.32)) : Math.min(54, Math.max(16, slotW * 0.52));
    const gap = hasCtl ? Math.max(3, barW * 0.16) : 0;

    const lX = hasCtl ? cx - barW - gap / 2 : cx - barW / 2;
    const lY = yOf(lv);
    const lH = Math.max(2, (pt + ph) - lY);
    const locFail = it.locira && it.locira.passed === false;
    out.push(`<rect x="${lX.toFixed(1)}" y="${lY.toFixed(1)}" width="${barW.toFixed(1)}" height="${lH.toFixed(1)}" rx="4" fill="${locFail ? '#ef4444' : '#10b981'}" opacity="0.9"/>`);
    if (items.length <= 16) {
      out.push(`<text x="${(lX + barW/2).toFixed(1)}" y="${Math.max(pt+11, lY - 5).toFixed(1)}" text-anchor="middle" fill="${locFail ? '#fca5a5' : '#6ee7b7'}" font-size="10.5" font-weight="650">${esc(fmtB(lv))}</text>`);
    }

    if (cv !== null) {
      const cX = cx + gap / 2;
      const cY = yOf(cv);
      const cH = Math.max(2, (pt + ph) - cY);
      const ctlFail = it.control && it.control.passed === false;
      out.push(`<rect x="${cX.toFixed(1)}" y="${cY.toFixed(1)}" width="${barW.toFixed(1)}" height="${cH.toFixed(1)}" rx="4" fill="${ctlFail ? '#fb7185' : '#f59e0b'}" opacity="0.85"/>`);
      if (items.length <= 14) {
        out.push(`<text x="${(cX + barW/2).toFixed(1)}" y="${Math.max(pt+11, cY - 5).toFixed(1)}" text-anchor="middle" fill="#fcd34d" font-size="10.5" font-weight="650">${esc(fmtB(cv))}</text>`);
      }
    }

    const lbl = labelFn(it);
    const shortLbl = lbl.length > 22 ? lbl.slice(0, 20) + "…" : lbl;
    out.push(`<text transform="translate(${cx.toFixed(1)}, ${(pt + ph + 14).toFixed(1)}) rotate(-32)" text-anchor="end" fill="#cbd5e1" font-size="11.5" font-weight="600">${esc(shortLbl)}</text>`);

    const meta = tipMetaFn ? tipMetaFn(it, lv, cv) : {};
    let cmp = meta.cmp || "";
    if (!cmp && cv !== null && cv > 0) {
      const diff = lv - cv;
      if (Math.abs(diff) < 0.01) cmp = `Tied with ${ctlName}`;
      else if (higherIsBetter) cmp = diff > 0 ? `Locira +${fmtB(diff)} higher` : `${ctlName} +${fmtB(Math.abs(diff))} higher`;
      else cmp = diff < 0 ? `Locira saved ${fmtB(Math.abs(diff))} (${((Math.abs(diff)/cv)*100).toFixed(1)}%)` : `Locira +${fmtB(diff)} more (${((diff/cv)*100).toFixed(1)}%)`;
    }
    const tipObj = {
      title: meta.title || lbl,
      rows: meta.rows || null,
      locLabel: meta.locLabel || "Locira",
      locVal: meta.locVal || fmtB(lv),
      ctlLabel: ctlName,
      ctlVal: cv !== null ? (meta.ctlVal || fmtB(cv)) : null,
      cmp,
      note: meta.note || explain,
    };
    out.push(
      `<g class="hover-col" data-chart-tip="${esc(JSON.stringify(tipObj))}">` +
      `<rect class="hover-bg" x="${gx.toFixed(1)}" y="${pt}" width="${slotW.toFixed(1)}" height="${ph}" fill="transparent"/>` +
      `</g>`
    );
  });

  return `<svg class="chart-svg" viewBox="0 0 ${w} ${h}">${out.join("")}</svg>`;
}

/* 3. Full-width Stacked Token Anatomy Bar Chart (1200 x 440) */
function svgStackedTokenBarChart(opts) {
  const { items, labelFn, ctlName = "Opponent" } = opts;
  if (!items || !items.length) {
    return '<div class="muted" style="padding:48px;text-align:center;font-size:13.5px;">Waiting for token breakdown data...</div>';
  }
  const w = 1200, h = 440, pl = 74, pr = 36, pt = 30, pb = 112;
  const pw = w - pl - pr, ph = h - pt - pb;

  const totals = items.map(it => {
    const l = it.locira || {};
    return Number(l.input_tokens || 0) + Number(l.output_tokens || 0);
  });
  const maxY = Math.max(1000, Math.ceil(Math.max(...totals, 1) * 1.15));
  const yOf = v => pt + ph - (Math.max(0, Math.min(maxY, v)) / maxY) * ph;

  let out = [];
  for (let i = 0; i <= 4; i++) {
    const gv = (maxY * i) / 4;
    const yy = yOf(gv);
    out.push(`<line x1="${pl}" y1="${yy.toFixed(1)}" x2="${w-pr}" y2="${yy.toFixed(1)}" stroke="#1b263b" stroke-width="1" stroke-dasharray="4 5"/>`);
    out.push(`<text x="${pl-12}" y="${(yy+4).toFixed(1)}" text-anchor="end" fill="#94a3b8" font-size="12.5">${esc(fmtTok(gv))}</text>`);
  }

  const slotW = pw / items.length;
  const barW = Math.min(54, Math.max(18, slotW * 0.52));

  items.forEach((it, i) => {
    const gx = pl + i * slotW;
    const cx = gx + slotW / 2;
    const bx = cx - barW / 2;
    const l = it.locira || {};
    const inT = Number(l.input_tokens || 0);
    const outT = Number(l.output_tokens || 0);
    const reasT = Math.min(outT, Number(l.reasoning_tokens || 0));
    const visT = Math.max(0, outT - reasT);
    const cacheT = Number(l.cache_read_tokens || 0);
    const totT = inT + outT;

    const segs = [
      { val: inT, color: "#38bdf8" },
      { val: reasT, color: "#8b5cf6" },
      { val: visT, color: "#10b981" },
    ];
    let curBase = 0;
    segs.forEach(s => {
      if (s.val <= 0) return;
      const yTop = yOf(curBase + s.val);
      const yBot = yOf(curBase);
      const sh = Math.max(1.5, yBot - yTop);
      out.push(`<rect x="${bx.toFixed(1)}" y="${yTop.toFixed(1)}" width="${barW.toFixed(1)}" height="${sh.toFixed(1)}" fill="${s.color}" opacity="0.9"/>`);
      curBase += s.val;
    });

    if (items.length <= 16) {
      out.push(`<text x="${cx.toFixed(1)}" y="${Math.max(pt+11, yOf(totT) - 6).toFixed(1)}" text-anchor="middle" fill="#e2e8f0" font-size="11" font-weight="650">${esc(fmtTok(totT))}</text>`);
    }
    const lbl = labelFn(it);
    const shortLbl = lbl.length > 22 ? lbl.slice(0, 20) + "…" : lbl;
    out.push(`<text transform="translate(${cx.toFixed(1)}, ${(pt + ph + 14).toFixed(1)}) rotate(-32)" text-anchor="end" fill="#cbd5e1" font-size="11.5" font-weight="600">${esc(shortLbl)}</text>`);

    const cachePct = (inT + cacheT) > 0 ? ((cacheT / (inT + cacheT)) * 100).toFixed(1) : "0.0";
    const c = it.control;
    const cTot = c ? Number(c.total_tokens || ((c.input_tokens||0) + (c.output_tokens||0))) : null;
    const rows = [
      { label: "● Input Tokens (Prompt + Context)", val: fmtNum(inT), cls: "comp" },
      { label: "● Reasoning / Thinking Tokens", val: `${fmtNum(reasT)} (${outT > 0 ? ((reasT/outT)*100).toFixed(0) : 0}% of out)`, cls: "violet" },
      { label: "● Visible Output Tokens", val: fmtNum(visT), cls: "locira" },
      { label: "Total Non-Cached Tokens", val: fmtNum(totT), cls: "" },
      { label: "Prompt Cache Read (Saved)", val: `${fmtNum(cacheT)} (${cachePct}% hit)`, cls: "muted" },
    ];
    if (cTot !== null) {
      rows.push({ label: `● ${ctlName} Total`, val: fmtNum(cTot), cls: "control" });
    }
    const tipObj = {
      title: `${lbl} — Token Anatomy`,
      rows,
      cmp: cTot && cTot > 0 ? (totT <= cTot ? `Locira saved ${fmtTok(cTot - totT)} (${(((cTot-totT)/cTot)*100).toFixed(1)}%)` : `Locira used +${fmtTok(totT - cTot)} more`) : "",
      note: "Stacked bar splits non-cached input context, internal reasoning tokens, and final visible output."
    };
    out.push(
      `<g class="hover-col" data-chart-tip="${esc(JSON.stringify(tipObj))}">` +
      `<rect class="hover-bg" x="${gx.toFixed(1)}" y="${pt}" width="${slotW.toFixed(1)}" height="${ph}" fill="transparent"/>` +
      `</g>`
    );
  });

  return `<svg class="chart-svg" viewBox="0 0 ${w} ${h}">${out.join("")}</svg>`;
}

/* 4. Full-width Accuracy vs Cost Frontier Scatter Plot (1200 x 440) */
function svgScatterFrontierChart(opts) {
  const { runs, xMetric = "tokens", ctlName = "Opponent" } = opts;
  const ptsLoc = [];
  const ptsCtl = [];
  runs.forEach(r => {
    const lx = xMetric === "time" ? Number(r.locira_total_time || 0) : Number(r.locira_total_tokens || 0);
    const ly = Number(r.locira_pass_rate || 0);
    if (lx > 0) ptsLoc.push({ r, x: lx, y: ly });
    if (r.control_memory !== "skip") {
      const cx = xMetric === "time" ? Number(r.control_total_time || 0) : Number(r.control_total_tokens || 0);
      const cy = Number(r.control_pass_rate || 0);
      if (cx > 0) ptsCtl.push({ r, x: cx, y: cy });
    }
  });
  if (!ptsLoc.length && !ptsCtl.length) {
    return '<div class="muted" style="padding:48px;text-align:center;font-size:13.5px;">No runs with cost telemetry checked above.</div>';
  }
  const w = 1200, h = 440, pl = 74, pr = 46, pt = 34, pb = 54;
  const pw = w - pl - pr, ph = h - pt - pb;
  const allX = [...ptsLoc.map(p => p.x), ...ptsCtl.map(p => p.x)];
  const minX = 0;
  const maxX = Math.max(10, Math.ceil(Math.max(...allX, 1) * 1.12));
  const xOf = v => pl + ((v - minX) / (maxX - minX)) * pw;
  const yOf = v => pt + ph - (Math.max(0, Math.min(100, v)) / 100) * ph;
  const fmtX = v => xMetric === "time" ? fmtTimeAxis(v) : fmtTok(v);
  const fmtXFull = v => xMetric === "time" ? fmtTime(v) : `${fmtNum(v)} tokens`;

  let out = [];
  // Sweet spot highlight in top-left quadrant
  out.push(`<rect x="${pl}" y="${pt}" width="${(pw*0.38).toFixed(1)}" height="${(ph*0.32).toFixed(1)}" rx="8" fill="rgba(16,185,129,0.06)" stroke="rgba(16,185,129,0.22)" stroke-dasharray="4 4"/>`);
  out.push(`<text x="${pl+12}" y="${pt+20}" fill="#34d399" font-size="11.5" font-weight="700">★ PARETO SWEET SPOT (High Accuracy · Low Cost)</text>`);

  for (let i = 0; i <= 4; i++) {
    const gy = i * 25;
    const yy = yOf(gy);
    out.push(`<line x1="${pl}" y1="${yy.toFixed(1)}" x2="${w-pr}" y2="${yy.toFixed(1)}" stroke="#1b263b" stroke-width="1" stroke-dasharray="4 5"/>`);
    out.push(`<text x="${pl-12}" y="${(yy+4).toFixed(1)}" text-anchor="end" fill="#94a3b8" font-size="12.5">${gy}%</text>`);
  }
  for (let i = 0; i <= 4; i++) {
    const gx = (maxX * i) / 4;
    const xx = xOf(gx);
    out.push(`<line x1="${xx.toFixed(1)}" y1="${pt}" x2="${xx.toFixed(1)}" y2="${pt+ph}" stroke="#151f32" stroke-width="1" stroke-dasharray="4 5"/>`);
    out.push(`<text x="${xx.toFixed(1)}" y="${h-22}" text-anchor="middle" fill="#94a3b8" font-size="12.5">${esc(fmtX(gx))}</text>`);
  }
  out.push(`<text x="${(pl + pw/2).toFixed(1)}" y="${h-4}" text-anchor="middle" fill="#64748b" font-size="11.5" font-weight="650">${xMetric === "time" ? "TOTAL EXAM WALL-CLOCK TIME (Lower = Faster → Left)" : "TOTAL EXAM TOKENS (Lower = Cheaper → Left)"}</text>`);

  if (ptsLoc.length >= 2) {
    out.push(`<polyline fill="none" stroke="#10b981" stroke-width="2" stroke-dasharray="5 4" opacity="0.65" points="${ptsLoc.map(p => xOf(p.x).toFixed(1)+","+yOf(p.y).toFixed(1)).join(" ")}"/>`);
  }

  ptsCtl.forEach(p => {
    const cx = xOf(p.x), cy = yOf(p.y);
    const tip = {
      title: `R${p.r.run_number} — ${ctlName}`,
      rows: [
        { label: "Pass Rate", val: `${p.y.toFixed(1)}% (${p.r.control_passed}/${p.r.control_total})`, cls: "control" },
        { label: xMetric === "time" ? "Total Time" : "Total Tokens", val: fmtXFull(p.x), cls: "" },
        { label: "Avg Turns", val: `${p.r.control_avg_turns}t/task`, cls: "muted" },
      ],
      note: `Brain: ${p.r.brain_profile} · Track: ${p.r.track}`
    };
    out.push(`<g class="scatter-pt" data-chart-tip="${esc(JSON.stringify(tip))}">` +
      `<polygon points="${cx.toFixed(1)},${(cy-8).toFixed(1)} ${(cx+8).toFixed(1)},${cy.toFixed(1)} ${cx.toFixed(1)},${(cy+8).toFixed(1)} ${(cx-8).toFixed(1)},${cy.toFixed(1)}" fill="#f59e0b" stroke="#070b13" stroke-width="2"/>` +
      `<text x="${(cx+11).toFixed(1)}" y="${(cy+4).toFixed(1)}" fill="#fbbf24" font-size="11.5" font-weight="700">R${p.r.run_number} Stock</text></g>`);
  });

  ptsLoc.forEach(p => {
    const cx = xOf(p.x), cy = yOf(p.y);
    const tip = {
      title: `R${p.r.run_number} — Locira Hermes`,
      rows: [
        { label: "Pass Rate", val: `${p.y.toFixed(1)}% (${p.r.locira_passed}/${p.r.locira_total})`, cls: "locira" },
        { label: "Total Tokens", val: fmtNum(p.r.locira_total_tokens), cls: "" },
        { label: "Total Time", val: fmtTime(p.r.locira_total_time), cls: "" },
        { label: "Tokens / Solved", val: fmtTok(p.r.locira_tokens_per_solved), cls: "comp" },
      ],
      note: `Brain: ${p.r.brain_profile} · Track: ${p.r.track} · Click row in table below to inspect.`
    };
    out.push(`<g class="scatter-pt" data-chart-tip="${esc(JSON.stringify(tip))}">` +
      `<circle cx="${cx.toFixed(1)}" cy="${cy.toFixed(1)}" r="8" fill="#10b981" stroke="#070b13" stroke-width="2.2"/>` +
      `<text x="${(cx+11).toFixed(1)}" y="${(cy+4).toFixed(1)}" fill="#6ee7b7" font-size="12" font-weight="750">R${p.r.run_number}</text></g>`);
  });

  return `<svg class="chart-svg" viewBox="0 0 ${w} ${h}">${out.join("")}</svg>`;
}

function render() {
  const st = DATA.state || {};
  const metrics = DATA.metrics || [];
  const runs = DATA.runs || [];
  const tracks = DATA.tracks || [];
  const brains = DATA.brains || ["main", "fresh"];
  const ctrlOn = !!DATA.control_enabled;
  const activeRunning = ctrlOn ? runs.some(r => r.is_live) : (st.status === "running" || st.status === "initializing");
  const sleepRunning = !!DATA.sleep_running;
  const skipCtl = st.control_memory === "skip";
  const agentId = (st.agent || "hermes").toLowerCase();
  const locLabel = agentId === "pi" ? "Locira Pi" : "Locira Hermes";
  const oppLabel = st.control_label || (skipCtl ? "Skipped (Locira Only)" : (st.control_memory === "hermes-stock" ? (agentId === "pi" ? "Pi Stock Memory" : "Hermes Stock Brain") : (agentId === "pi" ? "Pi (No Memory)" : "Control (No Memory)")));

  const trSel = document.getElementById("inTrack");
  if (trSel && trSel.options.length === 0 && tracks.length) {
    tracks.forEach(t => {
      const opt = document.createElement("option");
      opt.value = t.id;
      opt.textContent = `${t.id} — ${t.name}`;
      trSel.appendChild(opt);
    });
  }
  const brSel = document.getElementById("inBrain");
  if (brSel) {
    const existingB = Array.from(brSel.options).map(o => o.value);
    if (JSON.stringify(existingB) !== JSON.stringify(brains)) {
      const prev = brSel.value || "main";
      brSel.innerHTML = "";
      brains.forEach(b => {
        const opt = document.createElement("option");
        opt.value = b;
        opt.textContent = b === "main" ? "main (Persistent Lab Brain)" : (b === "fresh" ? "fresh (Cold Start)" : b);
        brSel.appendChild(opt);
      });
      if (brains.includes(prev)) brSel.value = prev;
    }
  }

  document.getElementById("controlCard").style.display = ctrlOn ? "block" : "none";
  applyLauncherState();
  document.getElementById("allRunsCard").style.display = runs.length ? "block" : "none";
  document.getElementById("crossRunBar").style.display = runs.length ? "block" : "none";
  document.getElementById("crossRunStageCard").style.display = runs.length ? "block" : "none";
  document.getElementById("btnStart").disabled = !ctrlOn || activeRunning || sleepRunning;
  document.getElementById("btnSleep").disabled = !ctrlOn || activeRunning || sleepRunning;
  document.getElementById("btnStop").disabled = !activeRunning;
  if (sleepRunning && !window._SLEEP_POLL_ACTIVE) pollSleepLog();
  document.getElementById("btnQuickStop").style.display = activeRunning ? "inline-flex" : "none";
  const btnJump = document.getElementById("btnJumpLive");
  if (btnJump) {
    const awayFromLive = !!(DATA.active_run_id && SELECTED_RUN_ID && SELECTED_RUN_ID !== DATA.active_run_id);
    btnJump.style.display = awayFromLive ? "inline-flex" : "none";
  }

  const chronoRuns = [...runs].sort((a,b) => (a.run_number - b.run_number) || a.run_id.localeCompare(b.run_id));
  const curTrack = st.track || (chronoRuns.length ? chronoRuns[chronoRuns.length - 1].track : "");
  const stockMatches = chronoRuns.filter(r =>
    r.control_memory !== "skip" &&
    (!curTrack || r.track === curTrack) &&
    (Number(r.control_pass_rate || 0) > 0 || Number(r.control_avg_turns || 0) > 0)
  );
  const stockBaseline = stockMatches.length ? stockMatches[stockMatches.length - 1] : null;
  const stockRef = (skipCtl && DATA.stock_baseline_ref && DATA.stock_baseline_ref.arm) ? DATA.stock_baseline_ref : null;
  const effOppLabel = (skipCtl && (stockRef || stockBaseline))
    ? `Hermes Stock (Baseline R${(stockRef || stockBaseline).run_number})`
    : oppLabel;

  ["legLoc1","legLoc2","thLocSummary"].forEach(id => {
    const el = document.getElementById(id);
    if (el) el.textContent = locLabel;
  });
  ["legOpp1","legOpp2","thOppSummary","legOppPractice"].forEach(id => {
    const el = document.getElementById(id);
    if (el) el.textContent = (id === "thOppSummary") ? (stockRef ? effOppLabel : oppLabel) : effOppLabel;
  });
  ["legOppWrap1","legOppWrap2"].forEach(id => {
    const el = document.getElementById(id);
    if (el) el.style.display = (!skipCtl || stockBaseline) ? "inline-flex" : "none";
  });
  const legOppPrac = document.getElementById("legOppPracticeWrap");
  if (legOppPrac) legOppPrac.style.display = skipCtl ? "none" : "inline-flex";

  const btnTF = document.getElementById("btnTrackFilter");
  if (btnTF) {
    btnTF.textContent = TRACK_FILTER_ONLY && curTrack ? `Showing: ${curTrack} only` : "Showing: All Tracks";
  }

  const bPort = st.brain_ui_port || 8791;
  const bLink = document.getElementById("brainLink");
  bLink.href = `http://127.0.0.1:${bPort}/`;
  bLink.textContent = `Open 3D Brain (:${bPort})`;

  const armModels = st.arm_models || {};
  const modelLbl = armModels.locira && armModels.control && armModels.locira !== armModels.control
    ? `Locira: ${armModels.locira} | Opp: ${armModels.control}`
    : (st.model || "Inkling-2-Mini-IQ4R");
  const viewBadge = (DATA.active_run_id && SELECTED_RUN_ID && SELECTED_RUN_ID !== DATA.active_run_id)
    ? '<span class="pill tie">VIEWING HISTORY</span> · '
    : (st.is_live || (DATA.active_run_id && SELECTED_RUN_ID === DATA.active_run_id) ? '<span class="pill pass">LIVE</span> · ' : "");
  document.getElementById("subHeader").innerHTML =
    `${viewBadge}Viewing Run #${st.run_number || "-"} (<span class="mono">${esc(st.run_id || "-")}</span>) · Agent: <strong>${esc(agentId)}</strong> · Brain: <strong>${esc(st.brain_profile || "main")}</strong> · Opponent: <strong>${esc(oppLabel)}</strong> · Model: <span class="mono">${esc(modelLbl)}</span> · Status: <strong>${esc(st.status || "idle")}</strong> (${esc(st.phase || "")})`;

  const latest = metrics.length ? metrics[metrics.length - 1] : null;
  const baseline = metrics.length ? metrics[0] : null;
  const loc = calcArmStats((latest && latest.arms && latest.arms.locira) || {});
  const ctlRawArm = (latest && latest.arms && latest.arms.control) || {};
  const ctl = calcArmStats(ctlRawArm);
  const cmpArm = (!skipCtl) ? ctl : (stockRef ? calcArmStats(stockRef.arm) : null);
  const cmpLabel = (!skipCtl) ? oppLabel : (stockRef ? `Stock R${stockRef.run_number}` : oppLabel);

  const locBase = calcArmStats((baseline && baseline.arms && baseline.arms.locira) || {});
  const ctlBase = calcArmStats((baseline && baseline.arms && baseline.arms.control) || {});
  const h2h = (latest && latest.h2h) || {};
  const rec = h2h.task_record || {};

  const deltaPp = skipCtl ? "0.0" : (loc.pass_rate - ctl.pass_rate).toFixed(1);
  const locGain = baseline ? (loc.pass_rate - locBase.pass_rate).toFixed(1) : "0.0";
  const ctlGain = baseline ? (ctl.pass_rate - ctlBase.pass_rate).toFixed(1) : "0.0";
  const winner = skipCtl ? "locira" : (h2h.winner || (loc.pass_rate > ctl.pass_rate ? "locira" : (ctl.pass_rate > loc.pass_rate ? "control" : "tie")));

  const wb = document.getElementById("winnerBanner");
  wb.className = "winner-banner " + (winner === "control" ? "control-win" : (winner === "tie" ? "tie-win" : ""));
  const winTitle = !latest ? "WAITING FOR BASELINE EXAM (CYCLE 0)" :
    (skipCtl ? "LOCIRA ONLY (SOLO TRAINING RUN)" :
    (winner === "locira" ? `${locLabel.toUpperCase()} LEADS / WINS` : (winner === "control" ? `${oppLabel.toUpperCase()} LEADS / WINS` : "HEAD-TO-HEAD TIED")));
  const advText = skipCtl ? (cmpArm ? `${(loc.pass_rate - cmpArm.pass_rate) >= 0 ? "+" : ""}${(loc.pass_rate - cmpArm.pass_rate).toFixed(1)} pp vs Stock` : "Locira Only") : `${Number(deltaPp)>0?'+':''}${deltaPp} pp`;
  const recText = skipCtl ? `${loc.passed}/${loc.total} Passed` : `${rec.locira_wins||0}W - ${rec.control_wins||0}L - ${rec.ties||0}T`;
  wb.innerHTML = `
    <div>
      <div class="kpi-title">Head-to-Head Verdict (Run #${st.run_number || "-"}, Cycle ${latest ? latest.cycle : 0}${latest && latest.in_progress ? " · Live" : ""})</div>
      <div style="font-size:21px;font-weight:750;margin-top:3px;" class="${winner==='locira'?'locira':(winner==='control'?'control':'')}">${winTitle}</div>
      <div class="kpi-sub">${esc(h2h.winner_reason || "Run Cycle 0 baseline to establish initial scores.")}</div>
    </div>
    <div class="row" style="gap:24px;">
      <div data-tip-title="Pass-Rate Advantage" data-tip="Percentage-point lead between Locira and Opponent (or Stock Baseline in solo runs)."><div class="kpi-title">Advantage <span class="info-dot">?</span></div><div class="kpi-val" style="font-size:22px;">${advText}</div></div>
      <div data-tip-title="Head-to-Head Record" data-tip="W = solo Locira wins, L = solo Opponent wins, T = tied tasks (both pass or both fail)."><div class="kpi-title">H2H Record <span class="info-dot">?</span></div><div class="kpi-val" style="font-size:22px;">${recText}</div></div>
      <div data-tip-title="Total Exam Time & Tokens" data-tip="Real-world wall-clock time and total non-cached tokens spent by Locira in this exam checkpoint."><div class="kpi-title">Locira Cost <span class="info-dot">?</span></div><div class="kpi-val" style="font-size:22px;">${fmtTime(loc.total_elapsed_s)} · ${fmtTok(loc.total_tokens)}</div></div>
      <div data-tip-title="Exam Rules" data-tip="Closed-book (web off) vs Open-book (web on) and per-task timeout limit."><div class="kpi-title">Exam Mode <span class="info-dot">?</span></div><div class="kpi-val" style="font-size:22px;">${esc(st.exam_web || "off")} · ${st.exam_time_limit || 600}s</div></div>
    </div>`;

  const brain = st.locira_telemetry || {};
  const lessons = brain.lessons || {};
  const timeDelta = cmpArm ? fmtDeltaPct(loc.total_elapsed_s, cmpArm.total_elapsed_s, true) : { text: "No opponent baseline yet", cls: "muted" };
  const tokDelta = cmpArm ? fmtDeltaPct(loc.total_tokens, cmpArm.total_tokens, true) : { text: "No opponent baseline yet", cls: "muted" };
  const kpiOppTitle = (skipCtl && (stockRef || stockBaseline)) ? `Hermes Stock Baseline (R${(stockRef || stockBaseline).run_number})` : oppLabel;
  const kpiOppVal = skipCtl
    ? (cmpArm ? `${cmpArm.pass_rate.toFixed(1)}%` : (stockBaseline ? `${Number(stockBaseline.control_pass_rate||0).toFixed(1)}%` : "—"))
    : `${ctl.pass_rate.toFixed(1)}%`;
  const kpiOppSub = skipCtl
    ? (cmpArm ? `${cmpArm.passed}/${cmpArm.total} passed · ${fmtTime(cmpArm.total_elapsed_s)} · ${fmtTok(cmpArm.total_tokens)} tok`
      : (stockBaseline ? `${stockBaseline.control_avg_turns||0} turns/task · ${stockBaseline.control_avg_time||0}s/task` : "Skipped (Locira-only run)"))
    : `${ctl.passed}/${ctl.total} passed · vs C0: ${Number(ctlGain)>0?'+':''}${ctlGain} pp`;

  document.getElementById("kpiCards").innerHTML = `
    <div class="card kpi-card" data-tip-title="Locira Pass Rate" data-tip="Percentage of held-out exam tasks solved cleanly by Locira, plus improvement since Cycle 0 baseline.">
      <div class="kpi-title">${esc(locLabel)} <span class="info-dot">?</span></div>
      <div class="kpi-val locira">${loc.pass_rate.toFixed(1)}%</div>
      <div class="kpi-sub">${loc.passed}/${loc.total} passed · vs C0: ${Number(locGain)>0?'+':''}${locGain} pp</div>
      <div class="kpi-delta muted">Compiled: ${loc.compiled}/${loc.total} · Timeouts: ${loc.timeouts}</div>
    </div>
    <div class="card kpi-card" data-tip-title="Opponent / Baseline Score" data-tip="Held-out exam pass rate for the opponent agent (or latest Hermes Stock Baseline on the same track during Locira-only runs).">
      <div class="kpi-title">${esc(kpiOppTitle)} <span class="info-dot">?</span></div>
      <div class="kpi-val control">${kpiOppVal}</div>
      <div class="kpi-sub">${kpiOppSub}</div>
      <div class="kpi-delta muted">${cmpArm ? `Timeouts: ${cmpArm.timeouts} · ${cmpArm.avg_turns} turns/task` : ""}</div>
    </div>
    <div class="card kpi-card" data-tip-title="Total Exam Wall-Clock Time" data-tip="Total real-world time taken to run all exam tasks, plus average per task and speed comparison vs Opponent/Stock.">
      <div class="kpi-title">Total Exam Time <span class="info-dot">?</span></div>
      <div class="kpi-val">${fmtTime(loc.total_elapsed_s)}</div>
      <div class="kpi-sub">Avg ${fmtTime(loc.avg_elapsed_s)}/task · Time/Solved: ${fmtTime(loc.time_per_solved)}</div>
      <div class="kpi-delta ${timeDelta.cls}">vs ${esc(cmpLabel)}: ${timeDelta.text}</div>
    </div>
    <div class="card kpi-card" data-tip-title="Total Exam Tokens" data-tip="Total non-cached Input + Output tokens across the exam, plus average per task and cost per solved task.">
      <div class="kpi-title">Total Exam Tokens <span class="info-dot">?</span></div>
      <div class="kpi-val">${fmtTok(loc.total_tokens)}</div>
      <div class="kpi-sub">Avg ${fmtTok(loc.avg_tokens_per_task)}/task · Tok/Solved: ${fmtTok(loc.tokens_per_solved)}</div>
      <div class="kpi-delta ${tokDelta.cls}">vs ${esc(cmpLabel)}: ${tokDelta.text}</div>
    </div>
    <div class="card kpi-card" data-tip-title="Efficiency & Reasoning Share" data-tip="Average LLM/tool turns per task, output generation speed (tok/s), and % of output spent on internal reasoning.">
      <div class="kpi-title">Efficiency &amp; Speed <span class="info-dot">?</span></div>
      <div class="kpi-val" style="font-size:25px;">${loc.avg_turns}t · ${loc.avg_output_tps} <span style="font-size:15px" class="muted">tok/s</span></div>
      <div class="kpi-sub">Reasoning: ${loc.reasoning_share_pct.toFixed(0)}% of out · Cache hit: ${loc.cache_hit_pct.toFixed(0)}%</div>
      <div class="kpi-delta muted">LLM: ${fmtTime(loc.total_llm_s)} · Tool overhead: ${fmtTime(loc.tool_overhead_s)}</div>
    </div>
    <div class="card kpi-card" data-tip-title="Locira Brain Telemetry" data-tip="Persistent memory items, autonomous curiosity discoveries, mastery-graduated lessons, and Amygdala warnings.">
      <div class="kpi-title">Locira Brain (${esc(st.brain_profile || "main")}) <span class="info-dot">?</span></div>
      <div class="kpi-val">${brain.items||0} <span class="muted" style="font-size:15px">items</span></div>
      <div class="kpi-sub">Discoveries: ${brain.discoveries_count||0} · Grad: ${lessons.graduated||0} · Warn: ${brain.warnings||0}</div>
      <div class="kpi-delta muted">Links: ${brain.links||0} · ONNX: ${brain.onnx_active ? "Active" : "Off"}</div>
    </div>`;

  // TAB 1: BIG CHART STAGE (CURRENT RUN)
  document.querySelectorAll("#runChartTabs .subtab-btn").forEach(b => b.classList.toggle("active", b.dataset.subtab === RUN_CHART_TAB));
  const runChartStage = document.getElementById("runChartStage");
  const runMatrixStage = document.getElementById("runMatrixStage");
  const runChartLegend = document.getElementById("runChartLegend");
  const runChartSub = document.getElementById("runChartSub");

  if (RUN_CHART_TAB === "matrix") {
    runChartStage.style.display = "none";
    runChartLegend.style.display = "none";
    runMatrixStage.style.display = "block";
    runChartSub.innerHTML = '<span class="pill pass">P</span> Passed &nbsp;·&nbsp; <span class="pill comp-pill">C</span> Compiled only &nbsp;·&nbsp; <span class="pill fail">F</span> Failed / Timed out &nbsp;(L = Locira, O = Opponent). Hover any cell for turns, time, and tokens.';
  } else {
    runChartStage.style.display = "block";
    runChartLegend.style.display = "flex";
    runMatrixStage.style.display = "none";
    if (RUN_CHART_TAB === "pass") {
      runChartSub.textContent = "Higher is better — % of held-out exam tasks solved cleanly at each checkpoint (C0 = before study).";
      runChartStage.innerHTML = svgLineChart({
        points: metrics,
        xLabelFn: m => `C${m.cycle}${m.in_progress ? "*" : ""}`,
        yLocFn: m => Number(((m.arms||{}).locira||{}).pass_rate || 0),
        yCtlFn: skipCtl ? null : (m => Number(((m.arms||{}).control||{}).pass_rate || 0)),
        unit: "%", maxOverride: 100, ctlName: effOppLabel, higherIsBetter: true,
        refLine: (skipCtl && stockBaseline) ? { value: Number(stockBaseline.control_pass_rate||0), label: `Stock ${Number(stockBaseline.control_pass_rate||0).toFixed(0)}%`, sublabel: `Hermes Stock (R${stockBaseline.run_number})` } : null,
        tipMetaFn: (m) => {
          const la = (m.arms||{}).locira || {}, ca = (m.arms||{}).control || {};
          return {
            title: (m.cycle === 0 ? "Cycle 0 — Baseline Exam" : `Cycle ${m.cycle} — Exam Checkpoint`) + (m.in_progress ? " (Live)" : ""),
            locVal: `${Number(la.pass_rate||0).toFixed(1)}% (${la.passed||0}/${la.total||0})`,
            ctlVal: skipCtl ? null : `${Number(ca.pass_rate||0).toFixed(1)}% (${ca.passed||0}/${ca.total||0})`,
            note: "Higher pass rate means more held-out tasks passed every verifier check."
          };
        }
      });
    } else if (RUN_CHART_TAB === "time") {
      runChartSub.textContent = "Lower is better — total wall-clock exam time at each checkpoint.";
      runChartStage.innerHTML = svgLineChart({
        points: metrics,
        xLabelFn: m => `C${m.cycle}${m.in_progress ? "*" : ""}`,
        yLocFn: m => Number(((m.arms||{}).locira||{}).total_elapsed_s || 0),
        yCtlFn: skipCtl ? null : (m => Number(((m.arms||{}).control||{}).total_elapsed_s || 0)),
        yFmtFn: fmtTimeAxis, ctlName: effOppLabel, higherIsBetter: false,
        refLine: (skipCtl && stockRef) ? { value: Number(stockRef.arm.total_elapsed_s||0), label: `Stock ${fmtTime(stockRef.arm.total_elapsed_s)}`, sublabel: `Hermes Stock (R${stockRef.run_number})` } : null,
        tipMetaFn: (m) => {
          const la = calcArmStats((m.arms||{}).locira || {}), ca = calcArmStats((m.arms||{}).control || {});
          return {
            title: `Cycle ${m.cycle} — Total Exam Time`,
            locVal: `${fmtTime(la.total_elapsed_s)} (${fmtTime(la.avg_elapsed_s)}/task)`,
            ctlVal: skipCtl ? null : `${fmtTime(ca.total_elapsed_s)} (${fmtTime(ca.avg_elapsed_s)}/task)`,
            refVal: stockRef ? fmtTime(stockRef.arm.total_elapsed_s) : null,
            note: "Includes LLM generation + compiler/verifier time across all tasks."
          };
        }
      });
    } else if (RUN_CHART_TAB === "tokens") {
      runChartSub.textContent = "Lower is better — total non-cached Input + Output tokens spent across the full exam.";
      runChartStage.innerHTML = svgLineChart({
        points: metrics,
        xLabelFn: m => `C${m.cycle}${m.in_progress ? "*" : ""}`,
        yLocFn: m => Number(((m.arms||{}).locira||{}).total_tokens || 0),
        yCtlFn: skipCtl ? null : (m => Number(((m.arms||{}).control||{}).total_tokens || 0)),
        yFmtFn: fmtTok, ctlName: effOppLabel, higherIsBetter: false,
        refLine: (skipCtl && stockRef) ? { value: Number(stockRef.arm.total_tokens||0), label: `Stock ${fmtTok(stockRef.arm.total_tokens)}`, sublabel: `Hermes Stock (R${stockRef.run_number})` } : null,
        tipMetaFn: (m) => {
          const la = calcArmStats((m.arms||{}).locira || {}), ca = calcArmStats((m.arms||{}).control || {});
          const rows = [
            { label: "● Locira Total Tokens", val: `${fmtNum(la.total_tokens)} (${fmtTok(la.avg_tokens_per_task)}/task)`, cls: "locira" },
            { label: "   Input / Out / Reas", val: `${fmtTok(la.input_tokens)} / ${fmtTok(la.output_tokens)} / ${fmtTok(la.reasoning_tokens)}`, cls: "muted" },
            { label: "   Cache Read", val: `${fmtTok(la.cache_read_tokens)} (${la.cache_hit_pct.toFixed(0)}% hit)`, cls: "muted" },
          ];
          if (!skipCtl) rows.push({ label: `● ${oppLabel}`, val: fmtNum(ca.total_tokens), cls: "control" });
          else if (stockRef) rows.push({ label: `● Stock R${stockRef.run_number}`, val: fmtNum(stockRef.arm.total_tokens), cls: "control" });
          return { title: `Cycle ${m.cycle} — Exam Token Cost`, rows, note: "Lower token usage reduces API cost and latency." };
        }
      });
    } else if (RUN_CHART_TAB === "turns") {
      runChartSub.textContent = "Lower is better — average agent turns per exam task at each checkpoint.";
      runChartStage.innerHTML = svgLineChart({
        points: metrics,
        xLabelFn: m => `C${m.cycle}${m.in_progress ? "*" : ""}`,
        yLocFn: m => Number(((m.arms||{}).locira||{}).avg_turns || 0),
        yCtlFn: skipCtl ? null : (m => Number(((m.arms||{}).control||{}).avg_turns || 0)),
        unit: "t", ctlName: effOppLabel, higherIsBetter: false,
        refLine: (skipCtl && stockBaseline && Number(stockBaseline.control_avg_turns||0) > 0) ? { value: Number(stockBaseline.control_avg_turns||0), label: `Stock ${stockBaseline.control_avg_turns}t`, sublabel: `Hermes Stock (R${stockBaseline.run_number})` } : null,
        explain: "Fewer turns means Locira solved problems with less trial-and-error."
      });
    } else if (RUN_CHART_TAB === "tps") {
      runChartSub.textContent = "Higher is better — average local LLM output tokens per second during exams.";
      runChartStage.innerHTML = svgLineChart({
        points: metrics,
        xLabelFn: m => `C${m.cycle}${m.in_progress ? "*" : ""}`,
        yLocFn: m => Number(((m.arms||{}).locira||{}).avg_output_tps || 0),
        yCtlFn: skipCtl ? null : (m => Number(((m.arms||{}).control||{}).avg_output_tps || 0)),
        unit: " tok/s", ctlName: effOppLabel, higherIsBetter: true,
        refLine: (skipCtl && stockBaseline && Number(stockBaseline.control_tps||0) > 0) ? { value: Number(stockBaseline.control_tps||0), label: `Stock ${stockBaseline.control_tps}`, sublabel: `Hermes Stock (R${stockBaseline.run_number})` } : null,
        explain: "Useful for spotting GPU contention or speed gains from shorter contexts."
      });
    }
  }

  // Flip matrix & task ID list
  const recentM = metrics.slice(-12);
  document.getElementById("matrixHead").innerHTML = "<th>Task</th>" + recentM.map(m => `<th>C${m.cycle}${m.in_progress ? "*" : ""}</th>`).join("");
  const tids = [];
  const seenTid = new Set();
  [...(loc.tasks || []), ...(ctl.tasks || []), ...(cmpArm ? cmpArm.tasks : [])].forEach(t => {
    if (t && t.task_id && !seenTid.has(t.task_id)) {
      seenTid.add(t.task_id);
      tids.push(t.task_id);
    }
  });
  document.getElementById("matrixBody").innerHTML = tids.length ? tids.map(tid => {
    const cells = recentM.map(m => {
      const lt = (((m.arms||{}).locira||{}).tasks||[]).find(x => x.task_id === tid);
      const ct = (((m.arms||{}).control||{}).tasks||[]).find(x => x.task_id === tid);
      const lc = !lt ? "tie" : (lt.passed ? "pass" : (lt.compile_ok ? "comp-pill" : "fail"));
      const cc = !ct ? "tie" : (ct.passed ? "pass" : (ct.compile_ok ? "comp-pill" : "fail"));
      const lch = !lt ? "…" : (lt.passed ? "P" : (lt.compile_ok ? "C" : "F"));
      const cch = !ct ? "…" : (ct.passed ? "P" : (ct.compile_ok ? "C" : "F"));
      const lDesc = !lt ? "Pending..." : `${lt.passed ? "PASS" : (lt.compile_ok ? "COMPILED" : "FAIL")} · ${lt.turns||0}t · ${fmtTime(lt.elapsed_s||0)} · ${fmtTok(lt.total_tokens||0)} tok`;
      const cDesc = skipCtl ? null : (!ct ? "Pending..." : `${ct.passed ? "PASS" : (ct.compile_ok ? "COMPILED" : "FAIL")} · ${ct.turns||0}t · ${fmtTime(ct.elapsed_s||0)} · ${fmtTok(ct.total_tokens||0)} tok`);
      const cellTip = {
        title: `${tid} (Cycle ${m.cycle}${m.in_progress ? " · Live" : ""})`,
        locLabel: "Locira", locVal: lDesc,
        ctlLabel: oppLabel, ctlVal: cDesc,
        note: "P = Passed all checks, C = Compiled only, F = Failed or timed out, … = Running."
      };
      const oBadge = skipCtl ? "" : ` <span class="pill ${cc}">O:${cch}</span>`;
      return `<td data-chart-tip="${esc(JSON.stringify(cellTip))}" style="cursor:help;"><span class="pill ${lc}">L:${lch}</span>${oBadge}</td>`;
    }).join("");
    return `<tr><td class="mono">${esc(tid)}</td>${cells}</tr>`;
  }).join("") : '<tr><td class="muted">Waiting for exam tasks...</td></tr>';

  // Arm leaderboard
  const armEntries = [
    { name: locLabel, cls: "locira", d: loc, gain: locGain, delta: cmpArm ? (loc.pass_rate - cmpArm.pass_rate).toFixed(1) : "0.0", wins: rec.locira_wins || 0, rankKey: [loc.pass_rate, -(loc.avg_turns||999), -(loc.avg_elapsed_s||999)] },
  ];
  if (!skipCtl) {
    armEntries.push({ name: oppLabel, cls: "control", d: ctl, gain: ctlGain, delta: (ctl.pass_rate - loc.pass_rate).toFixed(1), wins: rec.control_wins || 0, rankKey: [ctl.pass_rate, -(ctl.avg_turns||999), -(ctl.avg_elapsed_s||999)] });
  } else if (cmpArm) {
    armEntries.push({ name: `Hermes Stock (Baseline R${stockRef.run_number})`, cls: "control", d: cmpArm, gain: "—", delta: (cmpArm.pass_rate - loc.pass_rate).toFixed(1), wins: "—", rankKey: [cmpArm.pass_rate, -(cmpArm.avg_turns||999), -(cmpArm.avg_elapsed_s||999)] });
  }
  armEntries.sort((a, b) => (b.rankKey[0]-a.rankKey[0]) || (b.rankKey[1]-a.rankKey[1]) || (b.rankKey[2]-a.rankKey[2]));

  document.getElementById("armLeaderboardBody").innerHTML = armEntries.map((a, i) => `
    <tr>
      <td><strong>#${i+1}</strong></td>
      <td><strong class="${a.cls}">${esc(a.name)}</strong></td>
      <td><strong>${a.d.pass_rate.toFixed(1)}%</strong></td>
      <td>${a.d.passed} / ${a.d.total}</td>
      <td>${a.gain === "—" ? "—" : `${Number(a.gain)>0?'+':''}${a.gain} pp`}</td>
      <td>${Number(a.delta)>0?'+':''}${a.delta} pp</td>
      <td>${a.wins}</td>
      <td><strong>${fmtTime(a.d.total_elapsed_s)}</strong></td>
      <td>${fmtTime(a.d.avg_elapsed_s)}</td>
      <td><strong>${fmtTok(a.d.total_tokens)}</strong></td>
      <td>${fmtTok(a.d.tokens_per_solved)}</td>
      <td>${a.d.avg_turns}</td>
      <td>${a.d.avg_output_tps} tok/s</td>
      <td>${a.d.cache_hit_pct.toFixed(1)}%</td>
      <td>${a.d.timeouts}</td>
    </tr>`).join("");

  // TAB 2: PER-TASK ANALYSIS
  document.querySelectorAll("#taskChartTabs .subtab-btn").forEach(b => b.classList.toggle("active", b.dataset.subtab === TASK_CHART_TAB));
  const taskBadge = document.getElementById("taskBaselineBadge");
  if (taskBadge) {
    if (skipCtl && stockRef) {
      taskBadge.style.display = "inline-block";
      taskBadge.textContent = `Comparing vs Stock Baseline R${stockRef.run_number}`;
    } else {
      taskBadge.style.display = "none";
    }
  }
  const thOppTask = document.getElementById("thOppTaskStatus");
  if (thOppTask) thOppTask.textContent = skipCtl && stockRef ? `Stock R${stockRef.run_number}` : "Opp Status";

  const lTasksMap = Object.fromEntries((loc.tasks || []).map(x => [x.task_id, x]));
  const cTasksMap = Object.fromEntries(((cmpArm && cmpArm.tasks) || []).map(x => [x.task_id, x]));
  const taskPairs = tids.map((tid, idx) => {
    const lt = lTasksMap[tid] || null;
    const ct = cTasksMap[tid] || null;
    const lTok = lt ? Number(lt.total_tokens || 0) : 0;
    const cTok = ct ? Number(ct.total_tokens || 0) : 0;
    return { tid, idx, locira: lt, control: ct, lTok, cTok, savings: cTok - lTok };
  });

  if (TASK_SORT_BY === "tokens_desc") taskPairs.sort((a, b) => b.lTok - a.lTok);
  else if (TASK_SORT_BY === "time_desc") taskPairs.sort((a, b) => Number((b.locira||{}).elapsed_s||0) - Number((a.locira||{}).elapsed_s||0));
  else if (TASK_SORT_BY === "turns_desc") taskPairs.sort((a, b) => Number((b.locira||{}).turns||0) - Number((a.locira||{}).turns||0));
  else if (TASK_SORT_BY === "savings_desc") taskPairs.sort((a, b) => b.savings - a.savings);

  const taskSub = document.getElementById("taskChartSub");
  const taskLeg = document.getElementById("taskChartLegend");
  const taskStage = document.getElementById("taskChartStage");
  const hasCmpTask = !!cmpArm;

  if (TASK_CHART_TAB === "anatomy") {
    taskSub.textContent = "Token anatomy per task: Input Context + Reasoning/Thinking + Visible Output (plus Cache Read in hover tooltip).";
    taskLeg.innerHTML = '<span><i class="swatch-sq comp-bg"></i>Input Context</span><span><i class="swatch-sq violet-bg"></i>Reasoning / Thinking</span><span><i class="swatch-sq locira-bg"></i>Visible Output</span>';
    taskStage.innerHTML = svgStackedTokenBarChart({ items: taskPairs, labelFn: p => p.tid, ctlName: cmpLabel });
  } else {
    taskLeg.innerHTML = `<span><i class="dot locira-bg"></i>${esc(locLabel)}</span>` + (hasCmpTask ? `<span><i class="dot control-bg"></i>${esc(cmpLabel)}</span>` : "") + `<span class="muted" style="font-size:11.5px;">(Red bar = task failed)</span>`;
    if (TASK_CHART_TAB === "tokens") {
      taskSub.textContent = "Lower is better — total non-cached tokens spent per exam task.";
      taskStage.innerHTML = svgGroupedBarChart({
        items: taskPairs, labelFn: p => p.tid,
        locValFn: p => Number((p.locira||{}).total_tokens || 0),
        ctlValFn: hasCmpTask ? (p => p.control ? Number(p.control.total_tokens || 0) : null) : null,
        yFmtFn: fmtTok, valFmtFn: fmtTok, ctlName: cmpLabel, higherIsBetter: false,
        tipMetaFn: (p) => {
          const lt = p.locira || {}, ct = p.control || null;
          const rows = [
            { label: "● Locira Total", val: `${fmtNum(lt.total_tokens)} (${lt.passed ? "PASS" : "FAIL"})`, cls: "locira" },
            { label: "   In / Out / Reas", val: `${fmtTok(lt.input_tokens)} / ${fmtTok(lt.output_tokens)} / ${fmtTok(lt.reasoning_tokens)}`, cls: "muted" },
            { label: "   Cache Read", val: fmtTok(lt.cache_read_tokens), cls: "muted" },
          ];
          if (ct) rows.push({ label: `● ${cmpLabel}`, val: `${fmtNum(ct.total_tokens)} (${ct.passed ? "PASS" : "FAIL"})`, cls: "control" });
          return { title: `${p.tid} — Tokens`, rows };
        }
      });
    } else if (TASK_CHART_TAB === "time") {
      taskSub.textContent = "Lower is better — wall-clock seconds per exam task vs the Exam Time Limit.";
      taskStage.innerHTML = svgGroupedBarChart({
        items: taskPairs, labelFn: p => p.tid,
        locValFn: p => Number((p.locira||{}).elapsed_s || 0),
        ctlValFn: hasCmpTask ? (p => p.control ? Number(p.control.elapsed_s || 0) : null) : null,
        yFmtFn: v => `${Math.round(v)}s`, valFmtFn: fmtTime, ctlName: cmpLabel, higherIsBetter: false,
        limitLine: st.exam_time_limit ? { value: Number(st.exam_time_limit), label: `Exam Limit ${st.exam_time_limit}s` } : null,
        tipMetaFn: (p) => {
          const lt = p.locira || {}, ct = p.control || null;
          const lllm = Number(lt.llm_duration_s != null ? lt.llm_duration_s : (lt.elapsed_s || 0));
          const ltool = Math.max(0, Number(lt.elapsed_s || 0) - lllm);
          const rows = [
            { label: "● Locira Total Time", val: fmtTime(lt.elapsed_s), cls: "locira" },
            { label: "   LLM / Tool Overhead", val: `${fmtTime(lllm)} / ${fmtTime(ltool)}`, cls: "muted" },
          ];
          if (ct) rows.push({ label: `● ${cmpLabel}`, val: fmtTime(ct.elapsed_s), cls: "control" });
          return { title: `${p.tid} — Solve Time`, rows };
        }
      });
    } else if (TASK_CHART_TAB === "turns") {
      taskSub.textContent = "Lower is better — LLM/tool turns needed per task.";
      taskStage.innerHTML = svgGroupedBarChart({
        items: taskPairs, labelFn: p => p.tid,
        locValFn: p => Number((p.locira||{}).turns || 0),
        ctlValFn: hasCmpTask ? (p => p.control ? Number(p.control.turns || 0) : null) : null,
        yFmtFn: v => `${Math.round(v)}t`, valFmtFn: v => `${v}t`, ctlName: cmpLabel, higherIsBetter: false,
        tipMetaFn: (p) => {
          const lt = p.locira || {}, ct = p.control || null;
          const rows = [{ label: "● Locira", val: `${lt.turns||0} turns · ${lt.tool_calls||0} tools`, cls: "locira" }];
          if (ct) rows.push({ label: `● ${cmpLabel}`, val: `${ct.turns||0} turns · ${ct.tool_calls||0} tools`, cls: "control" });
          return { title: `${p.tid} — Turns & Tools`, rows };
        }
      });
    } else if (TASK_CHART_TAB === "tps") {
      taskSub.textContent = "Higher is better — LLM output generation throughput per task.";
      taskStage.innerHTML = svgGroupedBarChart({
        items: taskPairs, labelFn: p => p.tid,
        locValFn: p => Number((p.locira||{}).output_tps || 0),
        ctlValFn: hasCmpTask ? (p => p.control ? Number(p.control.output_tps || 0) : null) : null,
        yFmtFn: v => `${Math.round(v)}`, valFmtFn: v => `${Number(v).toFixed(0)}`, ctlName: cmpLabel, higherIsBetter: true,
        explain: "Output tokens per second generated by the LLM server during this task."
      });
    }
  }

  document.getElementById("perTaskBody").innerHTML = taskPairs.map(({ tid, locira: lt, control: ct }) => {
    const w = skipCtl
      ? (lt && ct ? (lt.passed && !ct.passed ? "locira" : (!lt.passed && ct.passed ? "control" : "tie")) : ((lt && lt.passed) ? "locira" : "tie"))
      : ((h2h.per_task_winner || {})[tid] || "tie");
    const lp = !lt ? "tie" : (lt.passed ? "pass" : (lt.compile_ok ? "comp-pill" : "fail"));
    const cp = !ct ? "tie" : (ct.passed ? "pass" : (ct.compile_ok ? "comp-pill" : "fail"));
    const lLabel = !lt ? "PENDING" : (lt.passed ? "PASS" : (lt.compile_ok ? "COMP" : "FAIL"));
    const cLabel = !ct ? "—" : (ct.passed ? "PASS" : (ct.compile_ok ? "COMP" : "FAIL"));
    const tierNum = (lt && lt.tier) || (ct && ct.tier) || 0;
    const lllm = lt ? Number(lt.llm_duration_s != null ? lt.llm_duration_s : (lt.elapsed_s || 0)) : 0;
    const ltool = lt ? Math.max(0, Number(lt.elapsed_s || 0) - lllm) : 0;
    const td = (lt && ct && ct.total_tokens > 0) ? fmtDeltaPct(lt.total_tokens, ct.total_tokens, true) : { text: "—", cls: "muted" };
    return `<tr>
      <td class="mono">${esc(tid)}</td>
      <td>${tierNum ? "T" + tierNum : "—"}</td>
      <td><span class="pill ${w==='locira'?'pass':(w==='control'?'ctlpill':'tie')}">${w.toUpperCase()}</span></td>
      <td><span class="pill ${lp}" data-tip="${esc((lt && lt.error_summary) || (lt && lt.passed ? 'Passed all verifier checks cleanly.' : 'No error summary logged.'))}">${lLabel}</span></td>
      <td><strong>${lt ? fmtTok(lt.total_tokens) : "—"}</strong></td>
      <td class="mono">${lt ? `${fmtTok(lt.input_tokens)} / ${fmtTok(lt.output_tokens)} (${fmtTok(lt.reasoning_tokens)}r)` : "—"}</td>
      <td>${lt ? `${lt.turns||0}t / ${lt.tool_calls||0}c` : "—"}</td>
      <td>${lt ? `${fmtTime(lt.elapsed_s)} <span class="muted" style="font-size:11px;">(${fmtTime(lllm)}+${fmtTime(ltool)})</span>` : "—"}</td>
      <td>${lt ? (lt.output_tps||0) : "—"}</td>
      <td><span class="pill ${cp}" data-tip="${esc((ct && ct.error_summary) || (ct && ct.passed ? 'Passed all verifier checks.' : 'No comparison data.'))}">${cLabel}</span></td>
      <td>${ct ? fmtTok(ct.total_tokens) : "—"}</td>
      <td>${ct ? `${ct.turns||0}t` : "—"}</td>
      <td>${ct ? fmtTime(ct.elapsed_s) : "—"}</td>
      <td class="${td.cls}" style="font-weight:650;">${td.text}</td>
    </tr>`;
  }).join("") || '<tr><td colspan="14" class="muted">No task-level exam results yet.</td></tr>';

  // TAB 3: CROSS-RUN PROGRESS
  const eligibleRuns = chronoRuns.filter(r => {
    const hasData = (Number(r.locira_pass_rate||0) > 0) || (Number(r.control_pass_rate||0) > 0) || (Number(r.latest_cycle||0) > 0) || r.status === "completed";
    if (!hasData) return false;
    if (TRACK_FILTER_ONLY && curTrack && r.track !== curTrack) return false;
    return true;
  });
  window._ELIGIBLE_GRAPH_RUN_IDS = eligibleRuns.map(r => r.run_id);

  const checksEl = document.getElementById("graphRunChecks");
  if (checksEl) {
    checksEl.innerHTML = eligibleRuns.map(r => {
      const chk = !GRAPH_EXCLUDED.has(r.run_id);
      const tag = r.is_live ? "LIVE" : (r.control_memory === "skip" ? "solo" : "stock");
      return `<label class="graph-chip ${chk ? "" : "unchecked"}" data-tip="Toggle Run #${r.run_number} (${esc(r.run_id)}) in the cross-run charts."><input type="checkbox" ${chk ? "checked" : ""} onchange="toggleGraphRun('${esc(r.run_id)}', this.checked)" /><span>#${r.run_number} (${tag})</span></label>`;
    }).join("") || '<span class="muted" style="font-size:12.5px;">No completed runs to graph yet.</span>';
  }

  document.querySelectorAll("#crossChartTabs .subtab-btn").forEach(b => b.classList.toggle("active", b.dataset.subtab === CROSS_CHART_TAB));
  const btnFront = document.getElementById("btnFrontierToggle");
  if (btnFront) {
    btnFront.style.display = CROSS_CHART_TAB === "frontier" ? "inline-flex" : "none";
    btnFront.textContent = FRONTIER_X_METRIC === "tokens" ? "X-Axis: Total Tokens" : "X-Axis: Total Time";
  }

  const chartRuns = eligibleRuns.filter(r => !GRAPH_EXCLUDED.has(r.run_id));
  const emptyChartMsg = '<div class="muted" style="padding:48px;text-align:center;font-size:13.5px;">Check one or more runs above to graph them.</div>';
  const crossSub = document.getElementById("crossChartSub");
  const crossStage = document.getElementById("crossChartStage");

  if (!chartRuns.length) {
    crossSub.textContent = "Select one or more runs above to inspect cross-run trends.";
    crossStage.innerHTML = emptyChartMsg;
  } else if (CROSS_CHART_TAB === "pass") {
    crossSub.textContent = "Higher is better — exam pass rate achieved at the end of each sequential run.";
    crossStage.innerHTML = svgLineChart({
      points: chartRuns, xLabelFn: r => `R${r.run_number}`,
      yLocFn: r => Number(r.locira_pass_rate || 0),
      yCtlFn: r => r.control_memory === "skip" ? null : Number(r.control_pass_rate || 0),
      unit: "%", maxOverride: 100, ctlName: effOppLabel, higherIsBetter: true,
      refLine: (skipCtl && stockBaseline) ? { value: Number(stockBaseline.control_pass_rate||0), label: `Stock ${Number(stockBaseline.control_pass_rate||0).toFixed(0)}%`, sublabel: `Hermes Stock (R${stockBaseline.run_number})` } : null,
      tipMetaFn: r => ({
        title: `Run #${r.run_number} (${r.track} · brain: ${r.brain_profile})`,
        locVal: `${Number(r.locira_pass_rate||0).toFixed(1)}% (${r.locira_passed}/${r.locira_total})`,
        ctlVal: r.control_memory === "skip" ? null : `${Number(r.control_pass_rate||0).toFixed(1)}% (${r.control_passed}/${r.control_total})`,
      })
    });
  } else if (CROSS_CHART_TAB === "time") {
    crossSub.textContent = "Lower is better — total exam wall-clock time across sequential runs.";
    crossStage.innerHTML = svgLineChart({
      points: chartRuns, xLabelFn: r => `R${r.run_number}`,
      yLocFn: r => Number(r.locira_total_time || 0),
      yCtlFn: r => r.control_memory === "skip" ? null : Number(r.control_total_time || 0),
      yFmtFn: fmtTimeAxis, ctlName: effOppLabel, higherIsBetter: false,
      refLine: (skipCtl && stockBaseline && Number(stockBaseline.control_total_time||0) > 0) ? { value: Number(stockBaseline.control_total_time), label: `Stock ${fmtTime(stockBaseline.control_total_time)}`, sublabel: `Hermes Stock (R${stockBaseline.run_number})` } : null,
      tipMetaFn: r => ({
        title: `Run #${r.run_number} — Total Exam Time`,
        locVal: `${fmtTime(r.locira_total_time)} (${fmtTime(r.locira_avg_time)}/task)`,
        ctlVal: r.control_memory === "skip" ? null : `${fmtTime(r.control_total_time)} (${fmtTime(r.control_avg_time)}/task)`,
      })
    });
  } else if (CROSS_CHART_TAB === "tokens") {
    crossSub.textContent = "Lower is better — total exam tokens consumed across sequential runs.";
    crossStage.innerHTML = svgLineChart({
      points: chartRuns, xLabelFn: r => `R${r.run_number}`,
      yLocFn: r => Number(r.locira_total_tokens || 0),
      yCtlFn: r => r.control_memory === "skip" ? null : Number(r.control_total_tokens || 0),
      yFmtFn: fmtTok, ctlName: effOppLabel, higherIsBetter: false,
      refLine: (skipCtl && stockBaseline && Number(stockBaseline.control_total_tokens||0) > 0) ? { value: Number(stockBaseline.control_total_tokens), label: `Stock ${fmtTok(stockBaseline.control_total_tokens)}`, sublabel: `Hermes Stock (R${stockBaseline.run_number})` } : null,
      tipMetaFn: r => ({
        title: `Run #${r.run_number} — Total Exam Tokens`,
        locVal: `${fmtNum(r.locira_total_tokens)} (${fmtTok(r.locira_avg_tokens)}/task)`,
        ctlVal: r.control_memory === "skip" ? null : `${fmtNum(r.control_total_tokens)} (${fmtTok(r.control_avg_tokens)}/task)`,
      })
    });
  } else if (CROSS_CHART_TAB === "tok_solved") {
    crossSub.textContent = "Lower is better — total exam tokens divided by solved tasks (real cost per clean proof/solution).";
    crossStage.innerHTML = svgLineChart({
      points: chartRuns, xLabelFn: r => `R${r.run_number}`,
      yLocFn: r => Number(r.locira_tokens_per_solved || 0),
      yCtlFn: r => r.control_memory === "skip" ? null : Number(r.control_tokens_per_solved || 0),
      yFmtFn: fmtTok, ctlName: effOppLabel, higherIsBetter: false,
      refLine: (skipCtl && stockBaseline && Number(stockBaseline.control_tokens_per_solved||0) > 0) ? { value: Number(stockBaseline.control_tokens_per_solved), label: `Stock ${fmtTok(stockBaseline.control_tokens_per_solved)}`, sublabel: `Hermes Stock (R${stockBaseline.run_number})` } : null,
      tipMetaFn: r => ({
        title: `Run #${r.run_number} — Tokens per Solved Task`,
        locVal: `${fmtNum(Math.round(r.locira_tokens_per_solved||0))} tok/solved`,
        ctlVal: r.control_memory === "skip" ? null : `${fmtNum(Math.round(r.control_tokens_per_solved||0))} tok/solved`,
      })
    });
  } else if (CROSS_CHART_TAB === "turns") {
    crossSub.textContent = "Lower is better — average agent turns per exam task across runs.";
    crossStage.innerHTML = svgLineChart({
      points: chartRuns, xLabelFn: r => `R${r.run_number}`,
      yLocFn: r => Number(r.locira_avg_turns || 0),
      yCtlFn: r => r.control_memory === "skip" ? null : Number(r.control_avg_turns || 0),
      unit: "t", ctlName: effOppLabel, higherIsBetter: false,
      refLine: (skipCtl && stockBaseline && Number(stockBaseline.control_avg_turns||0) > 0) ? { value: Number(stockBaseline.control_avg_turns||0), label: `Stock ${stockBaseline.control_avg_turns}t`, sublabel: `Hermes Stock (R${stockBaseline.run_number})` } : null,
      tipMetaFn: r => ({
        title: `Run #${r.run_number} — Turns per Task`,
        locVal: `${r.locira_avg_turns||0} turns/task`,
        ctlVal: r.control_memory === "skip" ? null : `${r.control_avg_turns||0} turns/task`,
      })
    });
  } else if (CROSS_CHART_TAB === "frontier") {
    crossSub.textContent = "Accuracy vs Cost Pareto Frontier — top-left is optimal (high pass rate with fewer tokens or less wall-clock time).";
    crossStage.innerHTML = svgScatterFrontierChart({ runs: chartRuns, xMetric: FRONTIER_X_METRIC, ctlName: effOppLabel });
  }

  let displayRuns = [...runs];
  if (RUN_ORDER === "chrono") displayRuns = chronoRuns;
  else if (RUN_ORDER === "delta") displayRuns.sort((a,b) => (b.delta_pp - a.delta_pp) || (b.locira_pass_rate - a.locira_pass_rate));
  else if (RUN_ORDER === "time") displayRuns.sort((a,b) => ((a.locira_total_time||1e9) - (b.locira_total_time||1e9)));
  else if (RUN_ORDER === "tokens") displayRuns.sort((a,b) => ((a.locira_total_tokens||1e12) - (b.locira_total_tokens||1e12)));

  document.getElementById("allRunsBody").innerHTML = displayRuns.map(r => `
    <tr class="clickable ${r.run_id===SELECTED_RUN_ID?'selected-row':''}" onclick="selectRun('${esc(r.run_id)}')">
      <td onclick="event.stopPropagation()"><input type="checkbox" ${(!GRAPH_EXCLUDED.has(r.run_id)) ? 'checked' : ''} onchange="toggleGraphRun('${esc(r.run_id)}', this.checked)" title="Include this run in Cross-Run charts" /></td>
      <td><strong>#${r.run_number}</strong></td>
      <td class="mono">${esc(r.run_id)}${r.is_live ? ' <span class="pill pass">LIVE</span>' : ''}</td>
      <td>${esc(r.brain_profile || "fresh")}</td>
      <td>${esc(r.control_memory || "none")}</td>
      <td>${esc(r.status)}</td>
      <td>${r.latest_cycle}</td>
      <td class="locira"><strong>${Number(r.locira_pass_rate).toFixed(1)}%</strong></td>
      <td class="control">${r.control_memory==='skip' ? '—' : Number(r.control_pass_rate).toFixed(1)+'%'}</td>
      <td>${r.control_memory==='skip' ? '—' : (r.delta_pp>0?'+':'')+Number(r.delta_pp).toFixed(1)+' pp'}</td>
      <td class="mono">${fmtTime(r.locira_total_time)} / ${r.control_memory==='skip' ? '—' : fmtTime(r.control_total_time)}</td>
      <td class="mono">${fmtTok(r.locira_total_tokens)} / ${r.control_memory==='skip' ? '—' : fmtTok(r.control_total_tokens)}</td>
      <td class="mono">${r.locira_avg_turns||0} / ${r.control_memory==='skip' ? '—' : (r.control_avg_turns||0)}</td>
      <td><span class="pill ${r.winner==='locira'?'pass':(r.winner==='control'?'ctlpill':'tie')}">${esc(r.winner.toUpperCase())}</span></td>
      <td>${r.h2h_record}</td>
    </tr>`).join("") || '<tr><td colspan="15" class="muted">No saved runs yet.</td></tr>';

  // TAB 4: HEAD-TO-HEAD & EFFICIENCY
  const stTotals = st.study_totals || {};
  const locStudy = stTotals.locira || {};
  const ctlStudy = stTotals.control || {};
  const cmpArmSafe = cmpArm || calcArmStats({});
  const cmpStr = v => (cmpArm ? v : "—");

  const visualMetrics = [
    { label: "Exam Pass Rate", tip: "Percentage of held-out exam tasks solved cleanly.", lVal: loc.pass_rate, cVal: cmpArmSafe.pass_rate, lTxt: `${loc.pass_rate.toFixed(1)}%`, cTxt: cmpStr(`${cmpArmSafe.pass_rate.toFixed(1)}%`), max: 100 },
    { label: "Total Exam Time", tip: "Total wall-clock time across the entire exam (lower is better).", lVal: loc.total_elapsed_s, cVal: cmpArmSafe.total_elapsed_s, lTxt: fmtTime(loc.total_elapsed_s), cTxt: cmpStr(fmtTime(cmpArmSafe.total_elapsed_s)), max: Math.max(loc.total_elapsed_s, cmpArmSafe.total_elapsed_s, 1) },
    { label: "Total Exam Tokens", tip: "Total non-cached tokens spent across the exam (lower is cheaper).", lVal: loc.total_tokens, cVal: cmpArmSafe.total_tokens, lTxt: fmtTok(loc.total_tokens), cTxt: cmpStr(fmtTok(cmpArmSafe.total_tokens)), max: Math.max(loc.total_tokens, cmpArmSafe.total_tokens, 1) },
    { label: "Tokens / Solved Task", tip: "Total exam tokens divided by number of solved tasks (lower is better).", lVal: loc.tokens_per_solved, cVal: cmpArmSafe.tokens_per_solved, lTxt: fmtTok(loc.tokens_per_solved), cTxt: cmpStr(fmtTok(cmpArmSafe.tokens_per_solved)), max: Math.max(loc.tokens_per_solved, cmpArmSafe.tokens_per_solved, 1) },
    { label: "Avg Turns / Task", tip: "Average agent steps per task (lower is more direct).", lVal: loc.avg_turns, cVal: cmpArmSafe.avg_turns, lTxt: `${loc.avg_turns}t`, cTxt: cmpStr(`${cmpArmSafe.avg_turns}t`), max: Math.max(loc.avg_turns, cmpArmSafe.avg_turns, 1) },
    { label: "Output Speed (TPS)", tip: "Average LLM generation speed in tokens/sec (higher is faster).", lVal: loc.avg_output_tps, cVal: cmpArmSafe.avg_output_tps, lTxt: `${loc.avg_output_tps} tok/s`, cTxt: cmpStr(`${cmpArmSafe.avg_output_tps} tok/s`), max: Math.max(loc.avg_output_tps, cmpArmSafe.avg_output_tps, 1) },
    { label: "Prompt Cache Hit %", tip: "Share of input context served from KV cache (higher saves prefill compute).", lVal: loc.cache_hit_pct, cVal: cmpArmSafe.cache_hit_pct, lTxt: `${loc.cache_hit_pct.toFixed(1)}%`, cTxt: cmpStr(`${cmpArmSafe.cache_hit_pct.toFixed(1)}%`), max: 100 },
    { label: "Reasoning Share %", tip: "Fraction of output tokens spent on internal thinking/reasoning.", lVal: loc.reasoning_share_pct, cVal: cmpArmSafe.reasoning_share_pct, lTxt: `${loc.reasoning_share_pct.toFixed(1)}%`, cTxt: cmpStr(`${cmpArmSafe.reasoning_share_pct.toFixed(1)}%`), max: 100 },
  ];

  document.getElementById("h2hVisualBars").innerHTML = visualMetrics.map(vm => {
    const lw = Math.min(100, (vm.lVal / Math.max(vm.max, 1e-6)) * 100).toFixed(1);
    const cw = cmpArm ? Math.min(100, (vm.cVal / Math.max(vm.max, 1e-6)) * 100).toFixed(1) : "0";
    return `<div class="cmp-bar-row">
      <div class="muted" style="font-size:12.5px;font-weight:600;cursor:help;" data-tip="${esc(vm.tip)}">${esc(vm.label)} <span class="info-dot">?</span></div>
      <div>
        <div class="bar-wrap"><div class="bar locira-bg" style="width:${lw}%"></div><span>Locira</span><span class="mono"><strong>${esc(vm.lTxt)}</strong></span></div>
        ${cmpArm ? `<div class="bar-wrap"><div class="bar control-bg" style="width:${cw}%"></div><span>${esc(cmpLabel)}</span><span class="mono"><strong>${esc(vm.cTxt)}</strong></span></div>` : ""}
      </div>
    </div>`;
  }).join("");

  document.getElementById("tierBars").innerHTML = ["1","2","3"].map(t => {
    const lt = (loc.by_tier||{})[t] || {passed:0,total:0};
    const ct = (cmpArmSafe.by_tier||{})[t] || {passed:0,total:0};
    const lp = pct(lt.passed, lt.total), cp = pct(ct.passed, ct.total);
    const lTierTasks = (loc.tasks || []).filter(x => String(x.tier) === t);
    const lAvgT = lTierTasks.length ? lTierTasks.reduce((s,x)=>s+Number(x.elapsed_s||0),0)/lTierTasks.length : 0;
    const lAvgTok = lTierTasks.length ? lTierTasks.reduce((s,x)=>s+Number(x.total_tokens||0),0)/lTierTasks.length : 0;
    const tierDesc = t === "1" ? "Tier 1 (Basic)" : (t === "2" ? "Tier 2 (Intermediate)" : "Tier 3 (Hard)");
    return `<div class="tier-row">
      <div><strong style="font-size:12.5px;">${tierDesc}</strong><div class="muted" style="font-size:11px;">Avg ${fmtTime(lAvgT)} · ${fmtTok(lAvgTok)}</div></div>
      <div>
        <div class="bar-wrap"><div class="bar locira-bg" style="width:${lp}%"></div><span>Locira ${lp}% (${lt.passed}/${lt.total})</span></div>
        ${cmpArm ? `<div class="bar-wrap"><div class="bar control-bg" style="width:${cp}%"></div><span>${esc(cmpLabel)} ${cp}% (${ct.passed}/${ct.total})</span></div>` : ""}
      </div>
    </div>`;
  }).join("");

  const locGrandTok = loc.total_tokens + Number(locStudy.total_tokens || 0);
  const ctlGrandTok = cmpArm ? (cmpArmSafe.total_tokens + (skipCtl ? 0 : Number(ctlStudy.total_tokens || 0))) : 0;

  const h2hRows = [
    ["Exam Pass Rate", "Percentage of held-out tasks that compiled and passed all verifier tests.", `${loc.pass_rate.toFixed(1)}% (${loc.passed}/${loc.total})`, cmpStr(`${cmpArmSafe.pass_rate.toFixed(1)}% (${cmpArmSafe.passed}/${cmpArmSafe.total})`), cmpArm ? `${(loc.pass_rate-cmpArmSafe.pass_rate)>=0?'+':''}${(loc.pass_rate-cmpArmSafe.pass_rate).toFixed(1)} pp` : "—"],
    ["Compile Rate", "Tasks that compiled cleanly without syntax or type errors (even if assertions/lemmas failed).", `${pct(loc.compiled, loc.total)}% (${loc.compiled})`, cmpStr(`${pct(cmpArmSafe.compiled, cmpArmSafe.total)}% (${cmpArmSafe.compiled})`), cmpArm ? `${(loc.compiled-cmpArmSafe.compiled)>=0?'+':''}${loc.compiled-cmpArmSafe.compiled}` : "—"],
    ["Gain vs Cycle 0 Baseline", "Improvement from initial Cycle 0 score to the latest checkpoint in this run.", `${Number(locGain)>0?'+':''}${locGain} pp`, skipCtl ? "—" : `${Number(ctlGain)>0?'+':''}${ctlGain} pp`, skipCtl ? "—" : `${(Number(locGain)-Number(ctlGain))>0?'+':''}${(Number(locGain)-Number(ctlGain)).toFixed(1)} pp`],
    ["Task H2H Wins / Ties", "Individual tasks won exclusively by each arm vs tied tasks.", `${rec.locira_wins||0} solo wins`, skipCtl ? "—" : `${rec.control_wins||0} solo wins`, skipCtl ? "—" : `Both Pass: ${rec.both_pass||0} · Both Fail: ${rec.both_fail||0}`],
    ["Total / Avg Exam Time", "Total wall-clock time across all exam tasks and average time per task.", `${fmtTime(loc.total_elapsed_s)} (${fmtTime(loc.avg_elapsed_s)}/task)`, cmpStr(`${fmtTime(cmpArmSafe.total_elapsed_s)} (${fmtTime(cmpArmSafe.avg_elapsed_s)}/task)`), cmpArm ? fmtDeltaPct(loc.total_elapsed_s, cmpArmSafe.total_elapsed_s, true).text : "—"],
    ["Time per Solved Task", "Total exam time divided by the number of solved tasks.", fmtTime(loc.time_per_solved), cmpStr(fmtTime(cmpArmSafe.time_per_solved)), cmpArm ? fmtDeltaPct(loc.time_per_solved, cmpArmSafe.time_per_solved, true).text : "—"],
    ["LLM Time vs Tool Overhead", "Time spent waiting on LLM token generation vs running compilers/verifiers/tools.", `${fmtTime(loc.total_llm_s)} LLM + ${fmtTime(loc.tool_overhead_s)} tool`, cmpStr(`${fmtTime(cmpArmSafe.total_llm_s)} LLM + ${fmtTime(cmpArmSafe.tool_overhead_s)} tool`), "—"],
    ["Exam Timeouts", "Tasks that hit the per-task wall-clock timeout ceiling.", `${loc.timeouts} / ${loc.total}`, cmpStr(`${cmpArmSafe.timeouts} / ${cmpArmSafe.total}`), cmpArm ? `${loc.timeouts - cmpArmSafe.timeouts}` : "—"],
    ["Total Turns / Avg Turns", "Total LLM/tool interaction steps and average per exam task.", `${loc.total_turns} (${loc.avg_turns}/task)`, cmpStr(`${cmpArmSafe.total_turns} (${cmpArmSafe.avg_turns}/task)`), cmpArm ? `${(loc.avg_turns-cmpArmSafe.avg_turns)>0?'+':''}${(loc.avg_turns-cmpArmSafe.avg_turns).toFixed(2)}/task` : "—"],
    ["Tool Calls (Total / Avg)", "Shell, file, and search tool calls invoked during the exam.", `${loc.total_tool_calls} (${loc.avg_tool_calls}/task)`, cmpStr(`${cmpArmSafe.total_tool_calls} (${cmpArmSafe.avg_tool_calls}/task)`), cmpArm ? `${loc.total_tool_calls - cmpArmSafe.total_tool_calls}` : "—"],
    ["Input Tokens (Exam)", "Non-cached prompt & conversation context tokens processed across the exam.", fmtNum(loc.input_tokens), cmpStr(fmtNum(cmpArmSafe.input_tokens)), cmpArm ? fmtDeltaPct(loc.input_tokens, cmpArmSafe.input_tokens, true).text : "—"],
    ["Output Tokens (Exam)", "Total tokens generated by the model (reasoning + visible output).", fmtNum(loc.output_tokens), cmpStr(fmtNum(cmpArmSafe.output_tokens)), cmpArm ? fmtDeltaPct(loc.output_tokens, cmpArmSafe.output_tokens, true).text : "—"],
    ["Reasoning Tokens (Share %)", "Tokens spent on internal chain-of-thought reasoning and its share of output.", `${fmtNum(loc.reasoning_tokens)} (${loc.reasoning_share_pct.toFixed(1)}%)`, cmpStr(`${fmtNum(cmpArmSafe.reasoning_tokens)} (${cmpArmSafe.reasoning_share_pct.toFixed(1)}%)`), cmpArm ? fmtNum(loc.reasoning_tokens - cmpArmSafe.reasoning_tokens) : "—"],
    ["Cache Read Tokens (Hit %)", "Prompt tokens served from KV cache and resulting cache hit rate.", `${fmtNum(loc.cache_read_tokens)} (${loc.cache_hit_pct.toFixed(1)}%)`, cmpStr(`${fmtNum(cmpArmSafe.cache_read_tokens)} (${cmpArmSafe.cache_hit_pct.toFixed(1)}%)`), cmpArm ? `${(loc.cache_hit_pct - cmpArmSafe.cache_hit_pct) >= 0 ? '+' : ''}${(loc.cache_hit_pct - cmpArmSafe.cache_hit_pct).toFixed(1)} pp` : "—"],
    ["Total Exam Tokens (Avg/Task)", "Total non-cached Input + Output tokens across the exam and average per task.", `${fmtNum(loc.total_tokens)} (${fmtTok(loc.avg_tokens_per_task)}/task)`, cmpStr(`${fmtNum(cmpArmSafe.total_tokens)} (${fmtTok(cmpArmSafe.avg_tokens_per_task)}/task)`), cmpArm ? fmtDeltaPct(loc.total_tokens, cmpArmSafe.total_tokens, true).text : "—"],
    ["Tokens per Solved Task", "Total exam tokens divided by clean passes — true token cost per solved task.", fmtNum(Math.round(loc.tokens_per_solved)), cmpStr(fmtNum(Math.round(cmpArmSafe.tokens_per_solved))), cmpArm ? fmtDeltaPct(loc.tokens_per_solved, cmpArmSafe.tokens_per_solved, true).text : "—"],
    ["Cumulative Study Tokens", "Tokens spent on deliberate practice between exams in this run.", `${fmtNum(locStudy.total_tokens)} (${locStudy.turns||0} turns)`, skipCtl ? "—" : `${fmtNum(ctlStudy.total_tokens)} (${ctlStudy.turns||0} turns)`, skipCtl ? "—" : fmtNum((locStudy.total_tokens||0)-(ctlStudy.total_tokens||0))],
    ["Grand Total Tokens (Exam + Study)", "Combined token footprint of the latest exam plus all practice cycles in this run.", fmtNum(locGrandTok), cmpStr(fmtNum(ctlGrandTok)), cmpArm ? fmtDeltaPct(locGrandTok, ctlGrandTok, true).text : "—"],
    ["Avg Output Speed (TPS)", "Average and peak model output tokens per second during the exam.", `${loc.avg_output_tps} tok/s (peak ${loc.peak_output_tps})`, cmpStr(`${cmpArmSafe.avg_output_tps} tok/s (peak ${cmpArmSafe.peak_output_tps})`), cmpArm ? `${(loc.avg_output_tps - cmpArmSafe.avg_output_tps) >= 0 ? '+' : ''}${(loc.avg_output_tps - cmpArmSafe.avg_output_tps).toFixed(1)} tok/s` : "—"],
  ];

  document.getElementById("h2hSummaryBody").innerHTML = h2hRows.map(r => `
    <tr>
      <td data-tip-title="${esc(r[0])}" data-tip="${esc(r[1])}" style="cursor:help;"><strong>${esc(r[0])}</strong> <span class="info-dot">?</span></td>
      <td class="locira">${esc(r[2])}</td>
      <td class="control">${esc(r[3])}</td>
      <td class="mono">${esc(r[4])}</td>
    </tr>`).join("");

  // TAB 5: BRAIN & LOGS
  document.getElementById("brainKpis").innerHTML = `
    <div class="card kpi-card" data-tip-title="Memory Graph" data-tip="Total stored facts, rules, playbooks, and warnings, plus semantic graph links across topics.">
      <div class="kpi-title">Memory Graph (${esc(st.brain_profile || "main")}) <span class="info-dot">?</span></div>
      <div class="kpi-val">${brain.items||0} items</div>
      <div class="kpi-sub">${brain.links||0} links across ${brain.topics||0} topics</div>
    </div>
    <div class="card kpi-card" data-tip-title="Mastery Gate" data-tip="Lessons begin as Candidate, promote to Probationary after 2+ wins, Graduate to Permanent after mastery checks, or Quarantine on regressions.">
      <div class="kpi-title">Mastery Gate <span class="info-dot">?</span></div>
      <div class="kpi-val">${lessons.graduated||0} grad</div>
      <div class="kpi-sub">Cand: ${lessons.candidate||0} · Prob: ${lessons.probationary||0} · Quar: ${lessons.quarantined||0}</div>
    </div>
    <div class="card kpi-card" data-tip-title="Curiosity Pokes" data-tip="Autonomous research questions Locira investigates between practice tasks to build mechanistic understanding.">
      <div class="kpi-title">Curiosity Pokes <span class="info-dot">?</span></div>
      <div class="kpi-val">${brain.pokes_done||0} done</div>
      <div class="kpi-sub">Open: ${brain.pokes_open||0} · Seeds: ${brain.queued_seeds||0} · Discoveries: ${brain.discoveries_count||0}</div>
    </div>
    <div class="card kpi-card" data-tip-title="Amygdala & ONNX" data-tip="Amygdala stores failure warnings to block repeated mistakes. ONNX Active indicates local CPU semantic embeddings & reranking are enabled.">
      <div class="kpi-title">Amygdala &amp; ONNX <span class="info-dot">?</span></div>
      <div class="kpi-val">${brain.warnings||0} warn</div>
      <div class="kpi-sub">ONNX Active: ${brain.onnx_active ? 'True' : 'False'}</div>
    </div>`;

  document.querySelectorAll("#brainSubTabs .subtab-btn").forEach(b => b.classList.toggle("active", b.dataset.subtab === BRAIN_SUB_TAB));
  ["practice", "discoveries", "logs"].forEach(p => {
    const el = document.getElementById("brainPane-" + p);
    if (el) el.style.display = BRAIN_SUB_TAB === p ? "block" : "none";
  });
  const brainSubDesc = document.getElementById("brainSubDesc");
  if (brainSubDesc) {
    brainSubDesc.textContent = BRAIN_SUB_TAB === "practice"
      ? "Tokens spent and outcomes recorded during deliberate practice cycles between exams."
      : (BRAIN_SUB_TAB === "discoveries" ? "Autonomous mechanistic discoveries stored in Locira's long-term memory." : "Real-time stdout/stderr tail from the selected run orchestrator.");
  }

  const shChrono = (st.study_history || []);
  document.getElementById("practiceChartStage").innerHTML = svgGroupedBarChart({
    items: shChrono,
    labelFn: s => `C${s.cycle}: ${s.task_id}`,
    locValFn: s => Number(s.locira_tokens || 0),
    ctlValFn: skipCtl ? null : (s => s.control_tokens != null ? Number(s.control_tokens) : null),
    yFmtFn: fmtTok, valFmtFn: fmtTok, ctlName: oppLabel, higherIsBetter: false,
    tipMetaFn: s => {
      const rows = [
        { label: "● Locira Practice", val: `${fmtNum(s.locira_tokens)} tok · ${s.locira_turns||0}t (${s.locira_passed ? "PASS" : "FAIL"})`, cls: "locira" },
      ];
      if (!skipCtl && s.control_tokens != null) {
        rows.push({ label: `● ${oppLabel}`, val: `${fmtNum(s.control_tokens)} tok · ${s.control_turns||0}t (${s.control_passed ? "PASS" : "FAIL"})`, cls: "control" });
      }
      return { title: `Cycle #${s.cycle} — ${s.task_id}`, rows, note: `Feedback: ${s.locira_action || "-"}${s.sleep_ran ? " + sleep" : ""}` };
    }
  });

  const sh = shChrono.slice().reverse().slice(0, 30);
  document.getElementById("studyBody").innerHTML = sh.map(s => `
    <tr>
      <td class="mono">#${s.cycle}</td>
      <td class="mono">${esc(s.task_id)}</td>
      <td><span class="pill ${s.locira_passed?'pass':'fail'}">${s.locira_passed?'PASS':'FAIL'}</span></td>
      <td>${(s.control_passed===null||s.control_passed===undefined)?'<span class="muted">—</span>':`<span class="pill ${s.control_passed?'pass':'fail'}">${s.control_passed?'PASS':'FAIL'}</span>`}</td>
      <td class="mono">${fmtNum(s.locira_tokens)} / ${s.locira_turns||0}t</td>
      <td class="mono">${fmtNum(s.control_tokens)} / ${s.control_turns||0}t</td>
      <td class="muted">${esc(s.locira_action||'-')}${s.sleep_ran?' + sleep':''}</td>
    </tr>`).join("") || '<tr><td colspan="7" class="muted">No practice cycles yet.</td></tr>';

  const discs = (brain.recent_discoveries || []).slice().reverse();
  document.getElementById("discList").innerHTML = discs.map(d =>
    `<li><span class="badge">${esc(d.topic||'research')}</span> <span class="pill tie">trust ${Number(d.trust||0).toFixed(2)}</span> ${esc(d.title)}</li>`
  ).join("") || '<li class="muted">No self-researched discoveries yet.</li>';

  const logBox = document.getElementById("logBox");
  if (logBox) {
    const nearBottom = (logBox.scrollHeight - logBox.scrollTop - logBox.clientHeight) < 40;
    logBox.textContent = DATA.log_tail || "No live log available.";
    if (nearBottom) logBox.scrollTop = logBox.scrollHeight;
  }

  // Guard against stale tooltip if hovered DOM node was replaced during 3s polling
  if (CURRENT_TIP_TARGET && !document.body.contains(CURRENT_TIP_TARGET)) {
    CURRENT_TIP_TARGET = null;
    const tipBox = document.getElementById("uiTooltip");
    if (tipBox) tipBox.style.display = "none";
  }
}

async function refresh() {
  try {
    if (DATA.control_enabled) {
      const rRuns = await fetch('/api/runs', {cache: 'no-store'});
      if (rRuns.ok) {
        const runsPayload = await rRuns.json();
        DATA.runs = runsPayload.runs || [];
        DATA.active_run_id = runsPayload.active_run_id || "";
        DATA.sleep_running = !!runsPayload.sleep_running;
        if (runsPayload.brains) DATA.brains = runsPayload.brains;
        const selectedExists = !!SELECTED_RUN_ID && DATA.runs.some(x => x.run_id === SELECTED_RUN_ID);
        if (!selectedExists) {
          USER_PINNED_RUN = false;
          SELECTED_RUN_ID = (DATA.active_run_id && DATA.runs.some(x => x.run_id === DATA.active_run_id))
            ? DATA.active_run_id
            : (DATA.runs.length ? DATA.runs[DATA.runs.length - 1].run_id : "");
        } else if (!USER_PINNED_RUN && DATA.active_run_id && DATA.active_run_id !== SELECTED_RUN_ID && DATA.runs.some(x => x.run_id === DATA.active_run_id)) {
          SELECTED_RUN_ID = DATA.active_run_id;
        }
        if (SELECTED_RUN_ID) {
          const rRun = await fetch('/api/run/' + encodeURIComponent(SELECTED_RUN_ID), {cache: 'no-store'});
          if (rRun.ok) {
            const rp = await rRun.json();
            DATA.state = rp.state || {};
            DATA.metrics = rp.metrics || [];
            DATA.log_tail = rp.log_tail || "";
            DATA.stock_baseline_ref = rp.stock_baseline_ref || null;
          }
        }
      }
    } else {
      const r = await fetch('/api/state', {cache: 'no-store'});
      if (r.ok) {
        const d = await r.json();
        DATA.state = d.state || DATA.state;
        DATA.metrics = d.metrics || DATA.metrics;
      }
    }
    render();
  } catch (_) {}
}

async function selectRun(runId) {
  SELECTED_RUN_ID = runId;
  USER_PINNED_RUN = !DATA.active_run_id || runId !== DATA.active_run_id;
  await refresh();
  window.scrollTo({ top: 0, behavior: "smooth" });
}

async function startRun() {
  const msg = document.getElementById("ctrlMsg");
  msg.textContent = "Starting...";
  const payload = {
    agent: document.getElementById("inAgent").value,
    track: document.getElementById("inTrack").value,
    brain_profile: document.getElementById("inBrain").value,
    control_memory: document.getElementById("inCtlMem").value,
    model: document.getElementById("inModel").value.trim(),
    reasoning: document.getElementById("inReasoning").value,
    control_endpoint: document.getElementById("inCtlEp").value.trim(),
    locira_endpoint: document.getElementById("inLocEp").value.trim(),
    max_cycles: Number(document.getElementById("inMaxCycles").value || 0),
    repeat_runs: Number(document.getElementById("inRepeatRuns").value || 0),
    eval_every: Number(document.getElementById("inEvalEvery").value || 2),
    sleep_every: Number(document.getElementById("inSleepEvery").value || 1),
    exam_web: document.getElementById("inExamWeb").value,
    exam_time_limit: Number(document.getElementById("inExamTimeLimit").value || 600),
    study_time_limit: Number(document.getElementById("inStudyTimeLimit").value || 600),
    max_turns: Number(document.getElementById("inMaxTurns").value || 60),
    exam_subset: Number(document.getElementById("inExamSubset").value || 0),
    web_min_interval: Number(document.getElementById("inWebGap").value || 25),
    web_max_per_hour: Number(document.getElementById("inWebHour").value || 24),
    web_max_per_session: Number(document.getElementById("inWebSess").value || 3),
    serialize_llm: document.getElementById("inSerialize").checked,
    no_seeds: document.getElementById("inNoSeeds").checked,
  };
  const r = await fetch('/api/start', {method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify(payload)});
  const res = await r.json();
  msg.textContent = res.ok ? `Started run ${res.run_id} (PID ${res.pid})` : `Error: ${res.error || 'failed'}`;
  if (res.run_id) {
    USER_PINNED_RUN = false;
    SELECTED_RUN_ID = res.run_id;
  }
  await refresh();
}

function toggleArenaSleepExpand() {
  const box = document.getElementById("sleepLiveLog");
  const btn = document.getElementById("btnExpandArenaSleep");
  if (!box) return;
  const expanded = box.style.maxHeight === "78vh";
  box.style.maxHeight = expanded ? "260px" : "78vh";
  if (btn) btn.textContent = expanded ? "⤢ Expand" : "▾ Compact";
}

function openArenaSleepPopout() {
  const w = window.open("", "arena-sleep-log", "width=1100,height=780,resizable=yes,scrollbars=yes");
  if (!w) {
    alert("Popup blocked — please allow popups for this page.");
    return;
  }
  const baseUrl = window.location.origin;
  const html = `<!doctype html><html><head><meta charset="utf-8"><title>Arena Sleep &amp; Dream Terminal</title>
  <style>
    body{margin:0;background:#070b14;color:#e2e8f0;font-family:system-ui,sans-serif;display:flex;flex-direction:column;height:100vh;}
    .bar{display:flex;align-items:center;justify-content:space-between;gap:10px;padding:10px 14px;background:#0f172a;border-bottom:1px solid #334155;font-size:13px;}
    .tools{display:flex;align-items:center;gap:8px;}
    button{background:#1e293b;color:#e2e8f0;border:1px solid #475569;border-radius:6px;padding:4px 10px;cursor:pointer;font-size:12px;}
    button:hover{background:#334155;}
    pre{flex:1;margin:0;padding:14px 16px;overflow:auto;font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;font-size:13px;line-height:1.5;white-space:pre-wrap;word-break:break-word;}
  </style></head><body>
  <div class="bar">
    <div><strong id="ttl">Arena Sleep &amp; Dream Log</strong> <span id="st" style="color:#94a3b8;margin-left:8px;">Connecting…</span></div>
    <div class="tools">
      <label style="display:inline-flex;align-items:center;gap:5px;font-size:12px;"><input id="auto" type="checkbox" checked> Auto-scroll</label>
      <button id="fdn">A-</button><button id="fup">A+</button><button id="cpy">Copy</button>
    </div>
  </div>
  <pre id="out">Loading…</pre>
  <script>
    const out = document.getElementById("out"), st = document.getElementById("st"), auto = document.getElementById("auto");
    let fs = 13;
    document.getElementById("fdn").onclick = () => { fs = Math.max(10, fs - 1); out.style.fontSize = fs + "px"; };
    document.getElementById("fup").onclick = () => { fs = Math.min(24, fs + 1); out.style.fontSize = fs + "px"; };
    document.getElementById("cpy").onclick = () => { navigator.clipboard && navigator.clipboard.writeText(out.textContent || ""); };
    async function tick() {
      try {
        const r = await fetch(${JSON.stringify(baseUrl)} + "/api/sleep/log", {cache:"no-store"});
        if (r.ok) {
          const d = await r.json();
          const near = (out.scrollHeight - out.scrollTop - out.clientHeight) < 40;
          out.textContent = d.log || "No sleep output yet.";
          st.textContent = d.running ? "LIVE · RUNNING" : (d.error ? "ERROR" : "FINISHED");
          if (auto.checked && near) out.scrollTop = out.scrollHeight;
        }
      } catch (_) { st.textContent = "Disconnected"; }
      setTimeout(tick, 1200);
    }
    tick();
  <\/script></body></html>`;
  w.document.open();
  w.document.write(html);
  w.document.close();
}

async function pollSleepLog() {
  window._SLEEP_POLL_ACTIVE = true;
  const card = document.getElementById("sleepLiveCard");
  const box = document.getElementById("sleepLiveLog");
  const badge = document.getElementById("sleepLiveBadge");
  const msg = document.getElementById("ctrlMsg");
  if (card) card.style.display = "block";
  try {
    while (true) {
      const r = await fetch('/api/sleep/log', {cache: 'no-store'});
      if (!r.ok) break;
      const d = await r.json();
      if (badge) {
        badge.textContent = d.running ? "SLEEPING / DREAMING…" : (d.error ? "ERROR" : "DONE");
      }
      if (box) {
        const nearBottom = (box.scrollHeight - box.scrollTop - box.clientHeight) < 36;
        box.textContent = d.log || "Starting Sleep & Dreaming container…";
        if (nearBottom) box.scrollTop = box.scrollHeight;
      }
      if (!d.running) {
        DATA.sleep_running = false;
        if (d.error) {
          msg.textContent = `Sleep error: ${d.error}`;
        } else if (d.result) {
          const tel = d.result.telemetry || {};
          msg.textContent = `Sleep complete in ${d.result.elapsed_s || 0}s — items=${tel.items||0}, discoveries=${tel.discoveries_count||0}`;
        } else {
          msg.textContent = "Sleep & Dream complete.";
        }
        await refresh();
        break;
      }
      await new Promise(resolve => setTimeout(resolve, 1500));
    }
  } finally {
    window._SLEEP_POLL_ACTIVE = false;
  }
}

async function sleepNow() {
  const msg = document.getElementById("ctrlMsg");
  msg.textContent = "Starting Sleep, Dreaming & Backup on persistent brain...";
  const payload = {
    agent: document.getElementById("inAgent").value,
    track: document.getElementById("inTrack").value,
    brain_profile: document.getElementById("inBrain").value,
    model: document.getElementById("inModel").value.trim(),
    reasoning: document.getElementById("inReasoning").value,
    locira_endpoint: document.getElementById("inLocEp").value.trim(),
  };
  const r = await fetch('/api/sleep', {method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify(payload)});
  const res = await r.json();
  if (res.ok) {
    DATA.sleep_running = true;
    render();
    msg.textContent = `Sleep & Dream running on ${res.brain_profile} (${res.track}) — watch live log below (or 3D Brain :8791)...`;
    pollSleepLog();
  } else {
    msg.textContent = `Sleep error: ${res.error || 'failed'}`;
  }
}

async function stopRun() {
  const msg = document.getElementById("ctrlMsg");
  const btnStop = document.getElementById("btnStop");
  const btnQuick = document.getElementById("btnQuickStop");
  if (btnStop) btnStop.disabled = true;
  if (btnQuick) btnQuick.disabled = true;
  msg.textContent = "Stopping test & cleaning up containers...";
  try {
    const r = await fetch('/api/stop', {method: 'POST'});
    const res = await r.json();
    USER_PINNED_RUN = false;
    await refresh();
    msg.textContent = res.ok ? "Test stopped cleanly — ready to Sleep or Start a new test." : `Stop: ${res.error || 'done'}`;
  } finally {
    if (btnQuick) btnQuick.disabled = false;
  }
}

render();
setInterval(refresh, 3000);
</script>
</body>
</html>
"""


def render_dashboard_html(
    state: dict[str, Any],
    metrics: list[dict[str, Any]],
    *,
    control_enabled: bool = False,
    tracks: list[dict[str, Any]] | None = None,
    brains: list[str] | None = None,
    runs: list[dict[str, Any]] | None = None,
    log_tail: str = "",
    stock_baseline_ref: dict[str, Any] | None = None,
) -> str:
    bootstrap = {
        "control_enabled": control_enabled,
        "state": state,
        "metrics": metrics,
        "tracks": tracks or [{"id": state.get("track", "zig-latest"), "name": state.get("track_name", "Modern Zig")}],
        "brains": brains or ["main", "fresh"],
        "runs": runs or [],
        "log_tail": log_tail,
        "stock_baseline_ref": stock_baseline_ref,
    }
    bootstrap_json = json.dumps(bootstrap).replace("</", "<\\/")
    return _HTML_TEMPLATE.replace("__BOOTSTRAP_JSON__", bootstrap_json)


def start_dashboard_server(
    *,
    port: int,
    get_snapshot: Callable[[], tuple[dict[str, Any], list[dict[str, Any]]]],
    on_stop: Callable[[], None] | None = None,
) -> tuple[ThreadingHTTPServer, threading.Thread]:
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, fmt: str, *args: Any) -> None:
            return

        def do_GET(self) -> None:
            state, metrics = get_snapshot()
            if self.path.startswith("/api/state"):
                body = json.dumps({"state": state, "metrics": metrics}).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return
            if self.path.startswith("/api/metrics"):
                body = json.dumps(metrics).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return

            html_bytes = render_dashboard_html(state, metrics, control_enabled=False).encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Length", str(len(html_bytes)))
            self.end_headers()
            self.wfile.write(html_bytes)

        def do_POST(self) -> None:
            if self.path == "/api/stop" and on_stop is not None:
                on_stop()
                body = json.dumps({"ok": True}).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return
            self.send_response(404)
            self.end_headers()

    server = ThreadingHTTPServer(("127.0.0.1", port), Handler)
    thread = threading.Thread(target=server.serve_forever, name="lab-dashboard", daemon=True)
    thread.start()
    return server, thread
