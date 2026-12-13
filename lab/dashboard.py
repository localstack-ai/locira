#!/usr/bin/env python3
"""Live 3-tab Leaderboard, Control Center, Cross-Run Progression, and H2H Statistics UI."""
from __future__ import annotations

import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Any, Callable


def render_dashboard_html(
    state: dict[str, Any],
    metrics: list[dict[str, Any]],
    *,
    control_enabled: bool = False,
    tracks: list[dict[str, Any]] | None = None,
    brains: list[str] | None = None,
    runs: list[dict[str, Any]] | None = None,
    log_tail: str = "",
) -> str:
    bootstrap = {
        "control_enabled": control_enabled,
        "state": state,
        "metrics": metrics,
        "tracks": tracks or [{"id": state.get("track", "zig-latest"), "name": state.get("track_name", "Modern Zig")}],
        "brains": brains or ["main", "fresh"],
        "runs": runs or [],
        "log_tail": log_tail,
    }
    bootstrap_json = json.dumps(bootstrap).replace("</", "<\\/")

    return f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>Locira vs Hermes Stock Brain — Self-Improvement Arena</title>
<style>
  :root {{
    --bg: #080c14; --panel: #101724; --panel2: #0c121d; --border: #1e2b40;
    --text: #e2e8f0; --muted: #94a3b8; --locira: #10b981; --control: #f59e0b;
    --fail: #ef4444; --comp: #38bdf8; --accent: #6366f1;
  }}
  * {{ box-sizing: border-box; }}
  body {{ margin: 0; padding: 20px; background: var(--bg); color: var(--text); font-family: system-ui, -apple-system, Segoe UI, sans-serif; }}
  .wrap {{ max-width: 1400px; margin: 0 auto; display: grid; gap: 16px; }}
  .topbar {{ display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 12px; }}
  h1 {{ margin: 0; font-size: 21px; font-weight: 700; letter-spacing: -0.01em; }}
  h2 {{ margin: 0 0 10px; font-size: 13.5px; font-weight: 600; color: #f8fafc; text-transform: uppercase; letter-spacing: .04em; }}
  .sub {{ color: var(--muted); font-size: 12.5px; margin-top: 3px; }}
  .mono {{ font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }}
  .row {{ display: flex; flex-wrap: wrap; gap: 10px; align-items: center; }}
  .tabs {{ display: flex; gap: 6px; border-bottom: 1px solid var(--border); padding-bottom: 8px; }}
  .tab-btn {{ background: transparent; color: var(--muted); border: 1px solid transparent; padding: 8px 14px; border-radius: 8px; cursor: pointer; font-size: 13px; font-weight: 600; }}
  .tab-btn.active {{ background: var(--panel); color: #fff; border-color: var(--border); }}
  .tab-panel {{ display: none; gap: 16px; }}
  .tab-panel.active {{ display: grid; }}
  .card {{ background: var(--panel); border: 1px solid var(--border); border-radius: 12px; padding: 16px; }}
  .grid-4 {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: 12px; }}
  .grid-2 {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(460px, 1fr)); gap: 14px; }}
  .btn {{ background: #1e293b; color: #e2e8f0; border: 1px solid #334155; padding: 8px 14px; border-radius: 8px; text-decoration: none; font-size: 13px; font-weight: 600; cursor: pointer; display: inline-flex; align-items: center; gap: 6px; }}
  .btn:hover {{ border-color: var(--locira); color: #fff; }}
  .btn-start {{ background: #065f46; border-color: #10b981; color: #ecfdf5; }}
  .btn-start:hover {{ background: #047857; }}
  .btn-stop {{ background: #7f1d1d; border-color: #ef4444; color: #fef2f2; }}
  .btn-stop:hover {{ background: #991b1b; }}
  .btn-sleep {{ background: #312e81; border-color: #6366f1; color: #eef2ff; }}
  .btn-sleep:hover {{ background: #3730a3; }}
  .btn:disabled {{ opacity: 0.45; cursor: not-allowed; }}
  .ctrl-grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 10px; align-items: end; }}
  label {{ display: grid; gap: 4px; font-size: 11px; color: var(--muted); text-transform: uppercase; letter-spacing: .04em; }}
  input, select {{ background: var(--panel2); color: var(--text); border: 1px solid var(--border); border-radius: 7px; padding: 7px 9px; font-size: 13px; width: 100%; }}
  input[type="checkbox"] {{ width: auto; padding: 0; margin: 0; accent-color: var(--locira); cursor: pointer; }}
  .graph-chip {{ display: inline-flex; align-items: center; gap: 6px; padding: 4px 9px; border-radius: 7px; background: var(--panel2); border: 1px solid var(--border); font-size: 12px; color: var(--text); cursor: pointer; text-transform: none; letter-spacing: 0; user-select: none; }}
  .graph-chip.unchecked {{ opacity: 0.55; }}
  .winner-banner {{ border-radius: 12px; padding: 14px 18px; display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 12px; border: 1px solid var(--border); background: linear-gradient(90deg, rgba(16,185,129,0.12), rgba(16,23,36,0.9)); }}
  .winner-banner.control-win {{ background: linear-gradient(90deg, rgba(245,158,11,0.14), rgba(16,23,36,0.9)); }}
  .winner-banner.tie-win {{ background: linear-gradient(90deg, rgba(99,102,241,0.14), rgba(16,23,36,0.9)); }}
  .kpi-title {{ color: var(--muted); font-size: 11px; text-transform: uppercase; letter-spacing: .05em; }}
  .kpi-val {{ font-size: 28px; font-weight: 700; margin: 4px 0; font-variant-numeric: tabular-nums; }}
  .kpi-sub {{ color: var(--muted); font-size: 12px; }}
  .locira {{ color: var(--locira); }}
  .control {{ color: var(--control); }}
  .locira-bg {{ background: var(--locira); }}
  .control-bg {{ background: var(--control); }}
  table {{ width: 100%; border-collapse: collapse; font-size: 12.5px; font-variant-numeric: tabular-nums; }}
  th, td {{ text-align: left; padding: 8px 8px; border-bottom: 1px solid #1a2436; vertical-align: middle; }}
  th {{ color: var(--muted); font-weight: 600; font-size: 11.5px; text-transform: uppercase; letter-spacing: .03em; }}
  tr.clickable {{ cursor: pointer; }}
  tr.clickable:hover {{ background: rgba(255,255,255,0.03); }}
  tr.selected-row {{ background: rgba(16,185,129,0.08); }}
  .pill {{ display: inline-block; padding: 2px 7px; border-radius: 5px; font-size: 11px; font-weight: 600; }}
  .pass {{ background: rgba(16,185,129,.18); color: #34d399; }}
  .comp {{ background: rgba(56,189,248,.16); color: #7dd3fc; }}
  .fail {{ background: rgba(239,68,68,.16); color: #fca5a5; }}
  .tie {{ background: rgba(148,163,184,.18); color: #cbd5e1; }}
  .ctlpill {{ background: rgba(245,158,11,.18); color: #fbbf24; }}
  .badge {{ background: #1e293b; color: #7dd3fc; padding: 2px 6px; border-radius: 4px; font-size: 11px; }}
  .legend {{ display: flex; gap: 16px; font-size: 12px; color: var(--muted); margin-bottom: 6px; }}
  .dot {{ display: inline-block; width: 10px; height: 10px; border-radius: 50%; margin-right: 6px; }}
  .logbox {{ background: #060910; border: 1px solid var(--border); border-radius: 8px; padding: 12px; font-size: 12px; line-height: 1.45; max-height: 360px; overflow-y: auto; white-space: pre-wrap; color: #cbd5e1; }}
  .muted {{ color: var(--muted); }}
  .tier-row {{ display: grid; grid-template-columns: 65px 1fr; align-items: center; gap: 10px; margin-bottom: 9px; }}
  .bar-wrap {{ position: relative; background: #0c121d; border: 1px solid #1e293b; border-radius: 6px; height: 22px; overflow: hidden; display: flex; align-items: center; padding: 0 8px; margin-bottom: 4px; }}
  .bar {{ position: absolute; left: 0; top: 0; bottom: 0; opacity: 0.28; }}
  .bar-wrap span {{ position: relative; z-index: 1; font-size: 12px; }}
  .info-dot {{ display: inline-flex; align-items: center; justify-content: center; width: 15px; height: 15px; border-radius: 50%; background: #1e293b; border: 1px solid #334155; color: #94a3b8; font-size: 10px; font-weight: 700; cursor: help; margin-left: 5px; vertical-align: middle; text-transform: none; letter-spacing: 0; user-select: none; }}
  .info-dot:hover {{ border-color: var(--comp); color: #fff; background: #26354d; }}
  .chart-sub {{ color: var(--muted); font-size: 12px; margin: -4px 0 10px; line-height: 1.4; }}
  .chart-svg {{ background: var(--panel2); border: 1px solid #182235; border-radius: 10px; display: block; }}
  .hover-guide {{ opacity: 0; transition: opacity .12s; pointer-events: none; }}
  .hover-col:hover .hover-guide {{ opacity: 1; }}
  #uiTooltip {{ position: fixed; z-index: 9999; pointer-events: none; display: none; max-width: 320px; background: rgba(10,15,26,0.97); border: 1px solid #334155; border-radius: 10px; padding: 10px 12px; box-shadow: 0 12px 32px rgba(0,0,0,0.55); font-size: 12px; line-height: 1.45; color: #e2e8f0; }}
  .tt-title {{ font-weight: 700; color: #f8fafc; margin-bottom: 6px; font-size: 12.5px; }}
  .tt-row {{ display: flex; justify-content: space-between; gap: 14px; margin: 3px 0; font-variant-numeric: tabular-nums; }}
  .tt-cmp {{ margin-top: 6px; padding-top: 6px; border-top: 1px solid #1e293b; font-weight: 600; color: #cbd5e1; }}
  .tt-note {{ margin-top: 5px; color: #94a3b8; font-size: 11.5px; }}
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
      <button class="btn" id="btnJumpLive" style="display:none;border-color:var(--locira);color:var(--locira);" onclick="jumpToLiveRun()">▶ Jump to Live Run</button>
      <button class="btn btn-stop" id="btnQuickStop" onclick="stopRun()">■ Stop Test</button>
      <a class="btn" id="brainLink" href="http://127.0.0.1:8791/" target="_blank" rel="noopener" onclick="return openBrainViewer(event)">Open 3D Brain (:8791)</a>
    </div>
  </div>

  <div class="tabs">
    <button class="tab-btn active" data-tab="leaderboard" onclick="switchTab('leaderboard')">Live Leaderboard &amp; Control</button>
    <button class="tab-btn" data-tab="h2h" onclick="switchTab('h2h')">Head-to-Head Statistics</button>
    <button class="tab-btn" data-tab="brain" onclick="switchTab('brain')">Locira Brain &amp; Live Logs</button>
  </div>

  <!-- TAB 1: LIVE LEADERBOARD & CONTROL -->
  <div class="tab-panel active" id="tab-leaderboard">
    <div class="card" id="controlCard">
      <h2>Test Launcher &amp; Brain Persistence Controls</h2>
      <div class="ctrl-grid">
        <label>Track<select id="inTrack"></select></label>
        <label>Brain Profile<select id="inBrain"></select></label>
        <label>Opponent Memory<select id="inCtlMem"><option value="hermes-stock">Hermes Stock Brain</option><option value="none">None (Stateless)</option><option value="skip">Skip (Locira Only — Full GPU)</option></select></label>
        <label>Model<input id="inModel" value="Inkling-2-Mini-IQ4R" /></label>
        <label>Reasoning<select id="inReasoning"><option value="none">none</option><option value="low">low</option><option value="medium">medium</option><option value="high">high</option><option value="xhigh">xhigh</option><option value="max" selected>max</option></select></label>
        <label>Control Endpoint<input id="inCtlEp" value="http://host.docker.internal:8000/v1" /></label>
        <label>Locira Endpoint<input id="inLocEp" value="http://host.docker.internal:8000/v1" /></label>
        <label>Cycles / Run<input id="inMaxCycles" type="number" min="0" value="4" /></label>
        <label>Repeat Runs (0=∞)<input id="inRepeatRuns" type="number" min="0" value="0" /></label>
        <label>Eval Every<input id="inEvalEvery" type="number" min="1" value="2" /></label>
        <label>Sleep Every<input id="inSleepEvery" type="number" min="1" value="1" /></label>
        <label>Exam Web<select id="inExamWeb"><option value="off">off (closed-book)</option><option value="on">on</option></select></label>
        <label>Exam Time Limit (s)<input id="inExamTimeLimit" type="number" min="15" value="600" /></label>
        <label>Study Time Limit (s)<input id="inStudyTimeLimit" type="number" min="30" value="600" /></label>
        <label>Exam Subset (0=All)<input id="inExamSubset" type="number" min="0" value="0" /></label>
        <label>Web Min Gap (s)<input id="inWebGap" type="number" min="0" value="25" /></label>
        <label>Web Max/Hour<input id="inWebHour" type="number" min="1" value="24" /></label>
        <label>Web Max/Session<input id="inWebSess" type="number" min="1" value="3" /></label>
      </div>
      <div class="row" style="margin-top:12px; justify-content:space-between;">
        <div class="row">
          <label style="display:flex;align-items:center;gap:6px;text-transform:none;font-size:12.5px;color:var(--text);">
            <input id="inSerialize" type="checkbox" checked style="width:auto" /> Serialize LLM turns (single GPU)
          </label>
          <span class="muted" id="ctrlMsg" style="font-size:12px;"></span>
        </div>
        <div class="row">
          <button class="btn btn-sleep" id="btnSleep" onclick="sleepNow()">Sleep &amp; Dream Now</button>
          <button class="btn btn-start" id="btnStart" onclick="startRun()">▶ Start Test</button>
          <button class="btn btn-stop" id="btnStop" onclick="stopRun()">■ Stop Test</button>
        </div>
      </div>
    </div>

    <div class="card" id="sleepLiveCard" style="display:none;">
      <div class="row" style="justify-content:space-between;margin-bottom:8px;">
        <h2 style="margin:0;">Live Sleep &amp; Dream Terminal <span class="badge" id="sleepLiveBadge">IDLE</span></h2>
        <div class="row" style="gap:6px;">
          <button class="btn" id="btnExpandArenaSleep" onclick="toggleArenaSleepExpand()">⤢ Expand</button>
          <button class="btn" onclick="openArenaSleepPopout()">↗ Pop Out Window</button>
          <button class="btn" onclick="document.getElementById('sleepLiveCard').style.display='none'">Hide</button>
        </div>
      </div>
      <pre class="logbox mono" id="sleepLiveLog" style="max-height:260px;"></pre>
    </div>

    <div class="winner-banner" id="winnerBanner"></div>
    <div class="grid-4" id="kpiCards"></div>

    <div class="card">
      <h2>Current Run — Arm Leaderboard <span class="info-dot" data-tip="Live standings for the selected run based on the latest exam checkpoint.">?</span></h2>
      <div style="overflow-x:auto">
        <table>
          <thead>
            <tr>
              <th>Rank</th>
              <th>Agent Arm</th>
              <th>Pass Rate <span class="info-dot" data-tip="Percentage of held-out exam tasks that compiled and passed all verifier checks.">?</span></th>
              <th>Passed / Total</th>
              <th>Gain vs C0 <span class="info-dot" data-tip="Change in exam pass rate since Cycle 0 baseline (before studying in this run).">?</span></th>
              <th>Adv (Δ pp) <span class="info-dot" data-tip="Percentage-point lead of this arm over the opponent on the latest exam.">?</span></th>
              <th>H2H Wins <span class="info-dot" data-tip="Tasks this arm passed while the opponent failed.">?</span></th>
              <th>Avg Turns <span class="info-dot" data-tip="Average LLM/tool steps per exam task. Lower means faster, more direct solving.">?</span></th>
              <th>Avg TPS <span class="info-dot" data-tip="Average output generation speed in tokens per second from your local LLM.">?</span></th>
              <th>Total Tokens</th>
              <th>Avg Time</th>
            </tr>
          </thead>
          <tbody id="armLeaderboardBody"></tbody>
        </table>
      </div>
    </div>

    <div class="grid-2">
      <div class="card">
        <h2>Exam Score Over Cycles <span class="info-dot" data-tip="Shows how exam accuracy changes as the agent studies practice tasks and runs sleep consolidation. Hover any point for exact numbers.">?</span></h2>
        <div class="chart-sub">Higher is better — % of held-out exam tasks solved cleanly at each checkpoint (C0 = before study).</div>
        <div class="legend"><span><i class="dot locira-bg"></i>Locira Hermes</span><span id="legOppWrap1"><i class="dot control-bg"></i><span id="legOpp1">Hermes Stock Brain</span></span></div>
        <div id="passChart"></div>
      </div>
      <div class="card">
        <h2>Task Results by Cycle <span class="info-dot" data-tip="Per-task outcome grid across checkpoints. Hover any cell to see pass/fail status, turns, and solve time for both arms.">?</span></h2>
        <div class="chart-sub"><span class="pill pass">P</span> Passed &nbsp;·&nbsp; <span class="pill comp">C</span> Compiled only &nbsp;·&nbsp; <span class="pill fail">F</span> Failed / Timed out &nbsp;(L = Locira, O = Opponent)</div>
        <div style="overflow-x:auto">
          <table><thead><tr id="matrixHead"></tr></thead><tbody id="matrixBody"></tbody></table>
        </div>
      </div>
    </div>

    <div class="card" id="crossRunBar" style="padding:10px 16px;">
      <div class="row" style="justify-content:space-between;">
        <div class="row" style="gap:6px;">
          <strong style="font-size:13px;text-transform:uppercase;letter-spacing:.04em;">Cross-Run Progress</strong>
          <span class="info-dot" data-tip="Compares completed exam results across sequential runs. Use checkboxes to pick which runs are plotted.">?</span>
        </div>
        <div class="row" style="gap:6px;">
          <button class="btn" onclick="setAllGraphRuns(true)">Check All</button>
          <button class="btn" onclick="setAllGraphRuns(false)">Uncheck All</button>
          <button class="btn" id="btnTrackFilter" onclick="toggleTrackFilter()">Showing: Current Track Only</button>
        </div>
      </div>
      <div id="graphRunChecks" class="row" style="margin-top:8px;gap:6px;flex-wrap:wrap;"></div>
    </div>

    <div class="grid-2" id="crossRunGrid">
      <div class="card">
        <h2>Score Across Runs <span class="info-dot" data-tip="Latest exam pass rate achieved in each completed run. Hover a run dot to compare Locira vs Opponent.">?</span></h2>
        <div class="chart-sub">Higher is better — shows whether long-term memory is raising exam pass rates over multiple runs.</div>
        <div class="legend"><span><i class="dot locira-bg"></i>Locira Hermes</span><span id="legOppWrap2"><i class="dot control-bg"></i><span id="legOpp2">Hermes Stock Brain</span></span></div>
        <div id="crossPassChart"></div>
      </div>
      <div class="card">
        <h2>Attempts Needed Across Runs <span class="info-dot" data-tip="Average number of agent turns used per exam task in each run. Fewer turns means the agent solves problems more directly.">?</span></h2>
        <div class="chart-sub">Lower is better — average agent turns per exam task across runs.</div>
        <div class="legend"><span><i class="dot locira-bg"></i>Locira Hermes</span><span id="legOppWrap3"><i class="dot control-bg"></i><span id="legOpp3">Hermes Stock Brain</span></span></div>
        <div id="crossTurnsChart"></div>
      </div>
    </div>

    <div class="card" id="allRunsCard">
      <div class="row" style="justify-content:space-between; margin-bottom:10px;">
        <h2 style="margin:0;">All Runs Timeline &amp; Leaderboard <span class="info-dot" data-tip="Click any run row to inspect its charts, tasks, and brain metrics above.">?</span></h2>
        <button class="btn" id="btnSortRuns" onclick="toggleRunOrder()">Order: Chronological (#1 → #N)</button>
      </div>
      <div style="overflow-x:auto">
        <table>
          <thead>
            <tr>
              <th>Graph</th><th>Run #</th><th>Run ID</th><th>Brain</th><th>Opponent</th><th>Status</th><th>Cycles</th>
              <th>Locira %</th><th>Opp %</th>
              <th>Δ pp <span class="info-dot" data-tip="Locira pass rate minus Opponent pass rate in percentage points.">?</span></th>
              <th>Avg Turns (L/O)</th><th>Avg Time (L/O)</th><th>Winner</th>
              <th>H2H (L-O-T) <span class="info-dot" data-tip="Solo task wins for Locira - Solo wins for Opponent - Tied tasks (both pass or both fail).">?</span></th>
            </tr>
          </thead>
          <tbody id="allRunsBody"></tbody>
        </table>
      </div>
    </div>
  </div>

  <!-- TAB 2: HEAD-TO-HEAD STATISTICS -->
  <div class="tab-panel" id="tab-h2h">
    <div class="grid-2">
      <div class="card">
        <h2>Head-to-Head Summary Scorecard <span class="info-dot" data-tip="Side-by-side breakdown of accuracy, token usage, turns, and speed on the latest exam.">?</span></h2>
        <table>
          <thead><tr><th>Metric</th><th>Locira Hermes</th><th id="thOppSummary">Opponent</th><th>Δ / Advantage</th></tr></thead>
          <tbody id="h2hSummaryBody"></tbody>
        </table>
      </div>
      <div class="card">
        <h2>Difficulty Tier Breakdown <span class="info-dot" data-tip="Exam tasks grouped by difficulty: Tier 1 = basic, Tier 2 = intermediate, Tier 3 = hard multi-lemma proofs.">?</span></h2>
        <div id="tierBars"></div>
        <h2 style="margin-top:16px">Average Turns per Task <span class="info-dot" data-tip="Average tool/LLM steps per exam task across cycles. Fewer turns means less trial-and-error.">?</span></h2>
        <div class="chart-sub">Lower is better — fewer steps needed per task.</div>
        <div class="legend"><span><i class="dot locira-bg"></i>Locira</span><span id="legOppWrap4"><i class="dot control-bg"></i><span id="legOpp4">Opponent</span></span></div>
        <div id="effTurnsChart"></div>
        <h2 style="margin-top:16px">Generation Speed (Tokens/sec) <span class="info-dot" data-tip="Average local LLM output speed during exams. Useful to spot GPU contention or slowdowns.">?</span></h2>
        <div class="chart-sub">Higher is better — local LLM throughput during exam cycles.</div>
        <div id="effTpsChart"></div>
      </div>
    </div>

    <div class="card">
      <h2>Per-Task Head-to-Head Breakdown (Latest Exam Cycle) <span class="info-dot" data-tip="Task-by-task results from the latest checkpoint. Hover a status pill to view any compiler/verifier error.">?</span></h2>
      <div style="overflow-x:auto">
        <table>
          <thead>
            <tr>
              <th>Task ID</th>
              <th>Tier <span class="info-dot" data-tip="T1 = basic, T2 = intermediate, T3 = hard.">?</span></th>
              <th>Winner</th>
              <th>Locira Status</th><th>L Turns</th><th>L Tokens (In/Out)</th><th>L TPS</th><th>L Time</th>
              <th>Opp Status</th><th>O Turns</th><th>O Tokens (In/Out)</th><th>O TPS</th><th>O Time</th>
            </tr>
          </thead>
          <tbody id="perTaskBody"></tbody>
        </table>
      </div>
    </div>
  </div>

  <!-- TAB 3: LOCIRA BRAIN & LIVE LOGS -->
  <div class="tab-panel" id="tab-brain">
    <div class="grid-4" id="brainKpis"></div>
    <div class="grid-2">
      <div class="card">
        <h2>Practice Cycle History <span class="info-dot" data-tip="Deliberate-practice tasks solved between exams, showing tokens used and how Locira recorded the outcome.">?</span></h2>
        <div style="overflow-x:auto">
          <table>
            <thead><tr><th>Cycle</th><th>Practice Task</th><th>Locira</th><th>Opponent</th><th>L Tokens / Turns</th><th>O Tokens / Turns</th><th>Feedback</th></tr></thead>
            <tbody id="studyBody"></tbody>
          </table>
        </div>
      </div>
      <div class="card">
        <h2>Latest Self-Researched Discoveries <span class="info-dot" data-tip="Mechanistic principles and pitfalls discovered autonomously via Locira curiosity pokes.">?</span></h2>
        <ul id="discList" style="margin:0;padding-left:18px;display:grid;gap:7px;font-size:13px;"></ul>
      </div>
    </div>
    <div class="card">
      <h2>Run Log Tail</h2>
      <pre class="logbox mono" id="logBox"></pre>
    </div>
  </div>
</div>
<div id="uiTooltip"></div>

<script>
let DATA = {bootstrap_json};
let SELECTED_RUN_ID = (DATA.state && DATA.state.run_id) || "";
let USER_PINNED_RUN = false;
let GRAPH_EXCLUDED = (() => {{
  try {{
    return new Set(JSON.parse(localStorage.getItem("arena_graph_excluded_v1") || "[]"));
  }} catch (_) {{
    return new Set();
  }}
}})();
let ACTIVE_TAB = "leaderboard";
let RUN_ORDER = "chrono"; // "chrono" | "delta"
let TRACK_FILTER_ONLY = true;
let CHART_SEQ = 0;

function saveGraphFilter() {{
  try {{
    localStorage.setItem("arena_graph_excluded_v1", JSON.stringify([...GRAPH_EXCLUDED]));
  }} catch (_) {{}}
}}

function toggleGraphRun(runId, checked) {{
  if (checked) GRAPH_EXCLUDED.delete(runId);
  else GRAPH_EXCLUDED.add(runId);
  saveGraphFilter();
  render();
}}

function setAllGraphRuns(checked) {{
  const ids = window._ELIGIBLE_GRAPH_RUN_IDS || [];
  ids.forEach(id => {{
    if (checked) GRAPH_EXCLUDED.delete(id);
    else GRAPH_EXCLUDED.add(id);
  }});
  saveGraphFilter();
  render();
}}

function jumpToLiveRun() {{
  USER_PINNED_RUN = false;
  SELECTED_RUN_ID = DATA.active_run_id || "";
  refresh();
}}

async function openBrainViewer(ev) {{
  if (ev) ev.preventDefault();
  const st = DATA.state || {{}};
  const brainEl = document.getElementById("inBrain");
  const trackEl = document.getElementById("inTrack");
  const brain_profile = (st.brain_profile && st.brain_profile !== "fresh")
    ? st.brain_profile
    : (brainEl ? brainEl.value : "lean4-v2");
  const track = st.track || (trackEl ? trackEl.value : "lean4");
  const win = window.open("about:blank", "_blank");
  try {{
    const r = await fetch('/api/brain-ui/open', {{
      method: 'POST',
      headers: {{'Content-Type': 'application/json'}},
      body: JSON.stringify({{ brain_profile, track }})
    }});
    const res = await r.json();
    if (res && res.ok) {{
      const targetUrl = res.url || "http://127.0.0.1:8791/";
      if (win) win.location.href = targetUrl;
      else window.open(targetUrl, "_blank", "noopener");
      return false;
    }}
    if (win) win.close();
    const msg = document.getElementById("ctrlMsg");
    if (msg) msg.textContent = "Brain Viewer error: " + ((res && res.error) || (res && res.message) || "unavailable");
  }} catch (err) {{
    if (win) win.close();
    const msg = document.getElementById("ctrlMsg");
    if (msg) msg.textContent = "Brain Viewer error: " + err;
  }}
  return false;
}}

function esc(s) {{
  return String(s ?? "").replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;").replace(/"/g,"&quot;");
}}
function fmtNum(n) {{ return Number(n || 0).toLocaleString(); }}
function pct(a, b) {{ return b > 0 ? ((a / b) * 100).toFixed(1) : "0.0"; }}
function infoTip(msg) {{ return `<span class="info-dot" data-tip="${{esc(msg)}}">?</span>`; }}

function switchTab(tab) {{
  ACTIVE_TAB = tab;
  document.querySelectorAll(".tab-btn").forEach(b => b.classList.toggle("active", b.dataset.tab === tab));
  document.querySelectorAll(".tab-panel").forEach(p => p.classList.toggle("active", p.id === "tab-" + tab));
}}

function toggleRunOrder() {{
  RUN_ORDER = RUN_ORDER === "chrono" ? "delta" : "chrono";
  document.getElementById("btnSortRuns").textContent =
    RUN_ORDER === "chrono" ? "Order: Chronological (#1 → #N)" : "Order: Best Δ pp";
  render();
}}

function toggleTrackFilter() {{
  TRACK_FILTER_ONLY = !TRACK_FILTER_ONLY;
  render();
}}

(function initTooltips() {{
  const box = () => document.getElementById("uiTooltip");
  function positionTip(e) {{
    const el = box();
    if (!el || el.style.display === "none") return;
    const pad = 14;
    const r = el.getBoundingClientRect();
    let x = e.clientX + 14;
    let y = e.clientY + 14;
    if (x + r.width + pad > window.innerWidth) x = Math.max(pad, e.clientX - r.width - 14);
    if (y + r.height + pad > window.innerHeight) y = Math.max(pad, e.clientY - r.height - 14);
    el.style.left = x + "px";
    el.style.top = y + "px";
  }}
  document.addEventListener("mouseover", e => {{
    const t = e.target.closest("[data-chart-tip], [data-tip]");
    const el = box();
    if (!t || !el) return;
    const cRaw = t.getAttribute("data-chart-tip");
    if (cRaw) {{
      try {{
        const d = JSON.parse(cRaw);
        let rows = `<div class="tt-title">${{esc(d.title)}}</div>`;
        rows += `<div class="tt-row"><span class="locira">● ${{esc(d.locLabel || "Locira")}}</span><strong>${{esc(d.locVal)}}</strong></div>`;
        if (d.ctlVal !== null && d.ctlVal !== undefined) {{
          rows += `<div class="tt-row"><span class="control">● ${{esc(d.ctlLabel || "Opponent")}}</span><strong>${{esc(d.ctlVal)}}</strong></div>`;
        }}
        if (d.cmp) rows += `<div class="tt-cmp">${{esc(d.cmp)}}</div>`;
        if (d.note) rows += `<div class="tt-note">${{esc(d.note)}}</div>`;
        el.innerHTML = rows;
      }} catch (_) {{
        el.textContent = cRaw;
      }}
    }} else {{
      el.innerHTML = `<div class="tt-note" style="margin-top:0;color:#e2e8f0;font-size:12px;">${{esc(t.getAttribute("data-tip"))}}</div>`;
    }}
    el.style.display = "block";
    positionTip(e);
  }});
  document.addEventListener("mousemove", positionTip);
  document.addEventListener("mouseout", e => {{
    const t = e.target.closest("[data-chart-tip], [data-tip]");
    const el = box();
    if (!t || !el) return;
    if (e.relatedTarget && t.contains(e.relatedTarget)) return;
    el.style.display = "none";
  }});
}})();

function svgSimpleChart(opts) {{
  const {{
    points, xLabelFn, yLocFn, yCtlFn, unit = "", maxOverride = null,
    ctlName = "Opponent", higherIsBetter = true, explain = "", tipMetaFn = null, refLine = null
  }} = opts;
  if (!points || !points.length) {{
    return '<div class="muted" style="padding:26px;text-align:center;">Waiting for data...</div>';
  }}
  const w = 680, h = 215, pl = 50, pr = 64, pt = 20, pb = 32;
  const pw = w - pl - pr, ph = h - pt - pb;
  const locVals = points.map(p => Number(yLocFn(p) ?? 0));
  const ctlRaw = yCtlFn ? points.map(p => yCtlFn(p)) : points.map(() => null);
  const hasCtl = ctlRaw.some(v => v !== null && v !== undefined && !Number.isNaN(Number(v)));
  const hasRef = refLine && refLine.value !== null && refLine.value !== undefined && !Number.isNaN(Number(refLine.value));
  const allVals = [...locVals, ...ctlRaw.filter(v => v !== null && v !== undefined && !Number.isNaN(Number(v))).map(Number)];
  if (hasRef) allVals.push(Number(refLine.value));
  const maxY = maxOverride || Math.max(5, Math.ceil(Math.max(...allVals, 1) * 1.15));
  const xOf = i => points.length === 1 ? pl + pw / 2 : pl + (i / (points.length - 1)) * pw;
  const yOf = v => pt + ph - (Math.max(0, Math.min(maxY, v)) / maxY) * ph;
  const gradId = "locArea_" + (++CHART_SEQ);

  let out = [
    `<defs><linearGradient id="${{gradId}}" x1="0" y1="0" x2="0" y2="1">` +
    `<stop offset="0%" stop-color="#10b981" stop-opacity="0.18"/>` +
    `<stop offset="100%" stop-color="#10b981" stop-opacity="0.01"/></linearGradient></defs>`
  ];

  for (let i = 0; i <= 3; i++) {{
    const gv = (maxY * i) / 3;
    const yy = yOf(gv);
    out.push(`<line x1="${{pl}}" y1="${{yy.toFixed(1)}}" x2="${{w-pr}}" y2="${{yy.toFixed(1)}}" stroke="#1e293b" stroke-width="1" stroke-dasharray="3 4"/>`);
    const tick = maxY === 100 ? Math.round(gv) : gv.toFixed(gv >= 10 ? 0 : 1);
    out.push(`<text x="${{pl-8}}" y="${{(yy+4).toFixed(1)}}" text-anchor="end" fill="#64748b" font-size="11">${{tick}}${{esc(unit)}}</text>`);
  }}

  const xStep = points.length > 10 ? Math.ceil(points.length / 8) : 1;
  points.forEach((p, i) => {{
    if (i % xStep === 0 || i === points.length - 1) {{
      out.push(`<text x="${{xOf(i).toFixed(1)}}" y="${{h-10}}" text-anchor="middle" fill="#94a3b8" font-size="11">${{esc(xLabelFn(p))}}</text>`);
    }}
  }});

  // Optional Stock Baseline reference line
  let refY = null;
  if (hasRef) {{
    refY = yOf(Number(refLine.value));
    out.push(`<line x1="${{pl}}" y1="${{refY.toFixed(1)}}" x2="${{w-pr}}" y2="${{refY.toFixed(1)}}" stroke="#f59e0b" stroke-width="1.6" stroke-dasharray="6 4" opacity="0.85"/>`);
  }}

  // Soft area under Locira line
  const locPts = points.map((p, i) => [xOf(i), yOf(locVals[i]), locVals[i]]);
  if (locPts.length >= 2) {{
    const areaD = `M ${{locPts[0][0].toFixed(1)}},${{(pt+ph).toFixed(1)}} ` +
      locPts.map(p => `L ${{p[0].toFixed(1)}},${{p[1].toFixed(1)}}`).join(" ") +
      ` L ${{locPts[locPts.length-1][0].toFixed(1)}},${{(pt+ph).toFixed(1)}} Z`;
    out.push(`<path d="${{areaD}}" fill="url(#${{gradId}})"/>`);
  }}

  // Opponent line & dots (skip nulls cleanly)
  let lastCtl = null;
  if (hasCtl) {{
    const ctlSegs = [];
    let cur = [];
    points.forEach((p, i) => {{
      const v = ctlRaw[i];
      if (v !== null && v !== undefined && !Number.isNaN(Number(v))) {{
        const ptItem = [xOf(i), yOf(Number(v)), Number(v)];
        cur.push(ptItem);
        lastCtl = ptItem;
      }} else if (cur.length) {{
        ctlSegs.push(cur);
        cur = [];
      }}
    }});
    if (cur.length) ctlSegs.push(cur);
    ctlSegs.forEach(seg => {{
      if (seg.length >= 2) {{
        out.push(`<polyline fill="none" stroke="#f59e0b" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" points="${{seg.map(p=>p[0].toFixed(1)+","+p[1].toFixed(1)).join(" ")}}"/>`);
      }}
      seg.forEach(([x,y]) => {{
        out.push(`<circle cx="${{x.toFixed(1)}}" cy="${{y.toFixed(1)}}" r="4" fill="#f59e0b" stroke="#080c14" stroke-width="1.6"/>`);
      }});
    }});
  }}

  // Locira line & dots (plus amber outer halo if Opponent dot is directly underneath)
  if (locPts.length >= 2) {{
    out.push(`<polyline fill="none" stroke="#10b981" stroke-width="2.8" stroke-linecap="round" stroke-linejoin="round" points="${{locPts.map(p=>p[0].toFixed(1)+","+p[1].toFixed(1)).join(" ")}}"/>`);
  }}
  locPts.forEach(([x,y], idx) => {{
    const cv = ctlRaw[idx];
    if (cv !== null && cv !== undefined && !Number.isNaN(Number(cv)) && Math.abs(y - yOf(Number(cv))) < 4) {{
      out.push(`<circle cx="${{x.toFixed(1)}}" cy="${{y.toFixed(1)}}" r="6.8" fill="none" stroke="#f59e0b" stroke-width="1.8" opacity="0.95"/>`);
    }}
    out.push(`<circle cx="${{x.toFixed(1)}}" cy="${{y.toFixed(1)}}" r="4.3" fill="#10b981" stroke="#080c14" stroke-width="1.8"/>`);
  }});

  // Clean labels on latest point / reference line (staggered so they never overlap)
  const lastLoc = locPts[locPts.length - 1];
  let locLblY = Math.max(14, Math.min(pt + ph - 4, lastLoc[1] + 4));
  const secondary = lastCtl ? {{ x: lastCtl[0] + 8, y: lastCtl[1], text: `${{lastCtl[2]}}${{unit}}` }}
    : (refY !== null ? {{ x: w - pr + 6, y: refY, text: refLine.label || `${{refLine.value}}${{unit}}` }} : null);

  if (secondary) {{
    let secLblY = Math.max(14, Math.min(pt + ph - 4, secondary.y + 4));
    if (Math.abs(lastLoc[0] + 8 - secondary.x) < 42 && Math.abs(locLblY - secLblY) < 14) {{
      if (lastLoc[1] <= secondary.y) {{
        locLblY = Math.max(13, locLblY - 7);
        secLblY = Math.min(pt + ph, secLblY + 7);
      }} else {{
        secLblY = Math.max(13, secLblY - 7);
        locLblY = Math.min(pt + ph, locLblY + 7);
      }}
    }}
    out.push(`<text x="${{secondary.x.toFixed(1)}}" y="${{secLblY.toFixed(1)}}" fill="#fbbf24" font-size="10.5" font-weight="700">${{esc(secondary.text)}}</text>`);
  }}
  out.push(`<text x="${{(lastLoc[0]+8).toFixed(1)}}" y="${{locLblY.toFixed(1)}}" fill="#34d399" font-size="11" font-weight="700">${{lastLoc[2]}}${{esc(unit)}}</text>`);

  // Interactive hover columns + guide line
  const slotW = points.length === 1 ? pw : pw / (points.length - 1);
  points.forEach((p, i) => {{
    const cx = xOf(i);
    const rx = Math.max(pl, cx - slotW / 2);
    const rw = Math.min(w - pr, cx + slotW / 2) - rx;
    const lv = locVals[i];
    const cv = ctlRaw[i] !== null && ctlRaw[i] !== undefined && !Number.isNaN(Number(ctlRaw[i])) ? Number(ctlRaw[i]) : null;
    const effCtl = cv !== null ? cv : (hasRef ? Number(refLine.value) : null);
    const effCtlLabel = cv !== null ? ctlName : (hasRef ? (refLine.sublabel || "Hermes Stock Baseline") : ctlName);
    const meta = tipMetaFn ? tipMetaFn(p, lv, cv) : {{}};
    let cmp = meta.cmp || "";
    if (!cmp && effCtl !== null) {{
      const diff = Number((lv - effCtl).toFixed(1));
      if (diff === 0) cmp = `Tied with ${{effCtlLabel}}`;
      else if (higherIsBetter) cmp = diff > 0 ? `Locira ahead by +${{diff}}${{unit}}` : `${{effCtlLabel}} ahead by +${{Math.abs(diff)}}${{unit}}`;
      else cmp = diff < 0 ? `Locira faster/fewer by ${{Math.abs(diff)}}${{unit}}` : `${{effCtlLabel}} lower by ${{diff}}${{unit}}`;
    }}
    const tipObj = {{
      title: meta.title || xLabelFn(p),
      locLabel: "Locira",
      locVal: meta.locVal || `${{lv}}${{unit}}`,
      ctlLabel: effCtlLabel,
      ctlVal: cv !== null ? (meta.ctlVal || `${{cv}}${{unit}}`) : (hasRef ? `${{refLine.value}}${{unit}}` : null),
      cmp,
      note: meta.note || explain,
    }};
    out.push(
      `<g class="hover-col" data-chart-tip="${{esc(JSON.stringify(tipObj))}}">` +
      `<line class="hover-guide" x1="${{cx.toFixed(1)}}" y1="${{pt}}" x2="${{cx.toFixed(1)}}" y2="${{pt+ph}}" stroke="rgba(148,163,184,0.38)" stroke-width="1.5"/>` +
      `<rect x="${{rx.toFixed(1)}}" y="${{pt}}" width="${{Math.max(12, rw).toFixed(1)}}" height="${{ph}}" fill="transparent"/>` +
      `</g>`
    );
  }});

  return `<svg class="chart-svg" viewBox="0 0 ${{w}} ${{h}}" width="100%" height="${{h}}">${{out.join("")}}</svg>`;
}}

function render() {{
  const st = DATA.state || {{}};
  const metrics = DATA.metrics || [];
  const runs = DATA.runs || [];
  const tracks = DATA.tracks || [];
  const brains = DATA.brains || ["main", "fresh"];
  const ctrlOn = !!DATA.control_enabled;
  const activeRunning = ctrlOn ? runs.some(r => r.is_live) : (st.status === "running" || st.status === "initializing");
  const sleepRunning = !!DATA.sleep_running;
  const skipCtl = st.control_memory === "skip";
  const oppLabel = st.control_label || (skipCtl ? "Skipped (Locira Only)" : (st.control_memory === "hermes-stock" ? "Hermes Stock Brain" : "Control (No Memory)"));

  // Populate tracks & brain dropdowns once
  const trSel = document.getElementById("inTrack");
  if (trSel.options.length === 0 && tracks.length) {{
    tracks.forEach(t => {{
      const opt = document.createElement("option");
      opt.value = t.id;
      opt.textContent = `${{t.id}} — ${{t.name}}`;
      trSel.appendChild(opt);
    }});
  }}
  const brSel = document.getElementById("inBrain");
  const existingB = Array.from(brSel.options).map(o => o.value);
  if (JSON.stringify(existingB) !== JSON.stringify(brains)) {{
    const prev = brSel.value || "main";
    brSel.innerHTML = "";
    brains.forEach(b => {{
      const opt = document.createElement("option");
      opt.value = b;
      opt.textContent = b === "main" ? "main (Persistent Lab Brain)" : (b === "fresh" ? "fresh (Cold Start)" : b);
      brSel.appendChild(opt);
    }});
    if (brains.includes(prev)) brSel.value = prev;
  }}

  document.getElementById("controlCard").style.display = ctrlOn ? "block" : "none";
  document.getElementById("allRunsCard").style.display = runs.length ? "block" : "none";
  document.getElementById("crossRunBar").style.display = runs.length ? "block" : "none";
  document.getElementById("crossRunGrid").style.display = runs.length ? "grid" : "none";
  document.getElementById("btnStart").disabled = !ctrlOn || activeRunning || sleepRunning;
  document.getElementById("btnSleep").disabled = !ctrlOn || activeRunning || sleepRunning;
  document.getElementById("btnStop").disabled = !activeRunning;
  if (sleepRunning && !window._SLEEP_POLL_ACTIVE) {{
    pollSleepLog();
  }}
  document.getElementById("btnQuickStop").style.display = activeRunning ? "inline-flex" : "none";
  const btnJump = document.getElementById("btnJumpLive");
  if (btnJump) {{
    const awayFromLive = !!(DATA.active_run_id && SELECTED_RUN_ID && SELECTED_RUN_ID !== DATA.active_run_id);
    btnJump.style.display = awayFromLive ? "inline-flex" : "none";
  }}

  const chronoRuns = [...runs].sort((a,b) => (a.run_number - b.run_number) || a.run_id.localeCompare(b.run_id));
  const curTrack = st.track || (chronoRuns.length ? chronoRuns[chronoRuns.length - 1].track : "");
  const stockMatches = chronoRuns.filter(r =>
    r.control_memory !== "skip" &&
    (!curTrack || r.track === curTrack) &&
    (Number(r.control_pass_rate || 0) > 0 || Number(r.control_avg_turns || 0) > 0)
  );
  const stockBaseline = stockMatches.length ? stockMatches[stockMatches.length - 1] : null;
  const effOppLabel = (skipCtl && stockBaseline) ? `Hermes Stock Baseline (R${{stockBaseline.run_number}})` : oppLabel;

  ["legOpp1","legOpp2","legOpp3","legOpp4","thOppSummary"].forEach(id => {{
    const el = document.getElementById(id);
    if (el) el.textContent = (id === "thOppSummary") ? oppLabel : effOppLabel;
  }});
  ["legOppWrap1","legOppWrap2","legOppWrap3","legOppWrap4"].forEach(id => {{
    const el = document.getElementById(id);
    if (el) el.style.display = (!skipCtl || stockBaseline) ? "inline-flex" : "none";
  }});

  const btnTF = document.getElementById("btnTrackFilter");
  if (btnTF) {{
    btnTF.textContent = TRACK_FILTER_ONLY && curTrack
      ? `Showing: ${{curTrack}} only`
      : "Showing: All Tracks";
  }}

  const bPort = st.brain_ui_port || 8791;
  const bLink = document.getElementById("brainLink");
  bLink.href = `http://127.0.0.1:${{bPort}}/`;
  bLink.textContent = `Open 3D Brain (:${{bPort}})`;

  const armModels = st.arm_models || {{}};
  const modelLbl = armModels.locira && armModels.control && armModels.locira !== armModels.control
    ? `Locira: ${{armModels.locira}} | Opp: ${{armModels.control}}`
    : (st.model || "Inkling-2-Mini-IQ4R");
  const viewBadge = (DATA.active_run_id && SELECTED_RUN_ID && SELECTED_RUN_ID !== DATA.active_run_id)
    ? '<span class="pill tie">VIEWING HISTORY</span> · '
    : (st.is_live || (DATA.active_run_id && SELECTED_RUN_ID === DATA.active_run_id) ? '<span class="pill pass">LIVE</span> · ' : "");
  document.getElementById("subHeader").innerHTML =
    `${{viewBadge}}Viewing Run #${{st.run_number || "-"}} (<span class="mono">${{esc(st.run_id || "-")}}</span>) · Brain: <strong>${{esc(st.brain_profile || "main")}}</strong> · Opponent: <strong>${{esc(oppLabel)}}</strong> · Model: <span class="mono">${{esc(modelLbl)}}</span> · Status: <strong>${{esc(st.status || "idle")}}</strong> (${{esc(st.phase || "")}})`;

  const latest = metrics.length ? metrics[metrics.length - 1] : null;
  const baseline = metrics.length ? metrics[0] : null;
  const loc = (latest && latest.arms && latest.arms.locira) || {{}};
  const ctl = (latest && latest.arms && latest.arms.control) || {{}};
  const locBase = (baseline && baseline.arms && baseline.arms.locira) || {{}};
  const ctlBase = (baseline && baseline.arms && baseline.arms.control) || {{}};
  const h2h = (latest && latest.h2h) || {{}};
  const rec = h2h.task_record || {{}};

  const locRate = Number(loc.pass_rate || 0);
  const ctlRate = Number(ctl.pass_rate || 0);
  const deltaPp = skipCtl ? "0.0" : (locRate - ctlRate).toFixed(1);
  const locGain = baseline ? (locRate - Number(locBase.pass_rate || 0)).toFixed(1) : "0.0";
  const ctlGain = baseline ? (ctlRate - Number(ctlBase.pass_rate || 0)).toFixed(1) : "0.0";
  const winner = skipCtl ? "locira" : (h2h.winner || (locRate > ctlRate ? "locira" : (ctlRate > locRate ? "control" : "tie")));

  const wb = document.getElementById("winnerBanner");
  wb.className = "winner-banner " + (winner === "control" ? "control-win" : (winner === "tie" ? "tie-win" : ""));
  const winTitle = !latest ? "WAITING FOR BASELINE EXAM (CYCLE 0)" :
    (skipCtl ? "LOCIRA ONLY (SOLO TRAINING RUN)" :
    (winner === "locira" ? "LOCIRA HERMES LEADS / WINS" : (winner === "control" ? `${{oppLabel.toUpperCase()}} LEADS / WINS` : "HEAD-TO-HEAD TIED")));
  const advText = skipCtl ? "Locira Only" : `${{Number(deltaPp)>0?'+':''}}${{deltaPp}} pp`;
  const recText = skipCtl ? `${{loc.passed||0}}/${{loc.total||0}} Passed` : `${{rec.locira_wins||0}}W - ${{rec.control_wins||0}}L - ${{rec.ties||0}}T`;
  wb.innerHTML = `
    <div>
      <div class="kpi-title">Head-to-Head Verdict (Run #${{st.run_number || "-"}}, Cycle ${{latest ? latest.cycle : 0}}${{latest && latest.in_progress ? " · Live" : ""}})</div>
      <div style="font-size:20px;font-weight:700;margin-top:2px;" class="${{winner==='locira'?'locira':(winner==='control'?'control':'')}}">${{winTitle}}</div>
      <div class="kpi-sub">${{esc(h2h.winner_reason || "Run Cycle 0 baseline to establish initial scores.")}}</div>
    </div>
    <div class="row" style="gap:20px;">
      <div><div class="kpi-title">Advantage ${{infoTip("Difference in pass rate (percentage points) between Locira and the opponent on the latest exam.")}}</div><div class="kpi-val" style="font-size:22px;">${{advText}}</div></div>
      <div><div class="kpi-title">H2H Task Record ${{infoTip("W = tasks only Locira passed, L = tasks only Opponent passed, T = tied tasks (both passed or both failed).")}}</div><div class="kpi-val" style="font-size:22px;">${{recText}}</div></div>
      <div><div class="kpi-title">Exam Mode ${{infoTip("Whether web search is off (closed-book) or on during exams, plus the per-task wall-clock timeout.")}}</div><div class="kpi-val" style="font-size:22px;">${{esc(st.exam_web || "off")}} · ${{st.exam_time_limit || 600}}s</div></div>
    </div>`;

  const brain = st.locira_telemetry || {{}};
  const lessons = brain.lessons || {{}};
  const kpiOppTitle = (skipCtl && stockBaseline) ? `Hermes Stock Baseline (R${{stockBaseline.run_number}})` : oppLabel;
  const kpiOppVal = skipCtl
    ? (stockBaseline ? `${{Number(stockBaseline.control_pass_rate||0).toFixed(1)}}%` : "—")
    : `${{ctlRate.toFixed(1)}}%`;
  const kpiOppSub = skipCtl
    ? (stockBaseline ? `${{stockBaseline.control_avg_turns||0}} turns/task · ${{stockBaseline.control_avg_time||0}}s/task` : "Skipped (Locira-only run)")
    : `${{ctl.passed||0}}/${{ctl.total||0}} passed · vs C0: ${{Number(ctlGain)>0?'+':''}}${{ctlGain}} pp`;
  document.getElementById("kpiCards").innerHTML = `
    <div class="card"><div class="kpi-title">Locira Hermes ${{infoTip("Latest held-out exam pass rate for the Locira-backed agent, plus gain over Cycle 0 baseline.")}}</div><div class="kpi-val locira">${{locRate.toFixed(1)}}%</div><div class="kpi-sub">${{loc.passed||0}}/${{loc.total||0}} passed · vs C0: ${{Number(locGain)>0?'+':''}}${{locGain}} pp</div></div>
    <div class="card"><div class="kpi-title">${{esc(kpiOppTitle)}} ${{infoTip("Latest held-out exam pass rate for the opponent baseline agent (shows last Stock run baseline during Locira-only runs).")}}</div><div class="kpi-val control">${{kpiOppVal}}</div><div class="kpi-sub">${{kpiOppSub}}</div></div>
    <div class="card"><div class="kpi-title">Efficiency (Turns / TPS) ${{infoTip("Average agent turns per exam task (lower is better) and LLM generation speed in tokens/sec.")}}</div><div class="kpi-val" style="font-size:22px;">${{skipCtl ? `${{loc.avg_turns||0}}${{stockBaseline ? ` vs ${{stockBaseline.control_avg_turns||0}}` : ""}} turns` : `${{loc.avg_turns||0}} vs ${{ctl.avg_turns||0}} turns`}}</div><div class="kpi-sub">${{skipCtl ? `${{loc.avg_output_tps||0}} out tok/s` : `${{loc.avg_output_tps||0}} vs ${{ctl.avg_output_tps||0}} out tok/s`}}</div></div>
    <div class="card"><div class="kpi-title">Locira Brain (${{esc(st.brain_profile || "main")}}) ${{infoTip("Total memories stored, autonomous curiosity discoveries, graduated permanent lessons, and Amygdala warnings.")}}</div><div class="kpi-val">${{brain.items||0}} <span class="muted" style="font-size:13px">items</span></div><div class="kpi-sub">Discoveries: ${{brain.discoveries_count||0}} · Grad: ${{lessons.graduated||0}} · Warn: ${{brain.warnings||0}}</div></div>`;

  // Arm leaderboard
  const armsRanked = [
    {{name: "Locira Hermes", cls: "locira", d: loc, gain: locGain, delta: (locRate - ctlRate).toFixed(1), wins: rec.locira_wins || 0, rankKey: [locRate, -(loc.avg_turns||999), -(loc.avg_elapsed_s||999)]}},
    {{name: oppLabel, cls: "control", d: ctl, gain: ctlGain, delta: (ctlRate - locRate).toFixed(1), wins: rec.control_wins || 0, rankKey: [ctlRate, -(ctl.avg_turns||999), -(ctl.avg_elapsed_s||999)]}},
  ].sort((a, b) => (b.rankKey[0]-a.rankKey[0]) || (b.rankKey[1]-a.rankKey[1]) || (b.rankKey[2]-a.rankKey[2]));

  document.getElementById("armLeaderboardBody").innerHTML = armsRanked.map((a, i) => `
    <tr>
      <td><strong>#${{i+1}}</strong></td>
      <td><strong class="${{a.cls}}">${{esc(a.name)}}</strong></td>
      <td><strong>${{Number(a.d.pass_rate||0).toFixed(1)}}%</strong></td>
      <td>${{a.d.passed||0}} / ${{a.d.total||0}}</td>
      <td>${{Number(a.gain)>0?'+':''}}${{a.gain}} pp</td>
      <td>${{Number(a.delta)>0?'+':''}}${{a.delta}} pp</td>
      <td>${{a.wins}}</td>
      <td>${{a.d.avg_turns||0}}</td>
      <td>${{a.d.avg_output_tps||0}} tok/s</td>
      <td>${{fmtNum(a.d.total_tokens)}}</td>
      <td>${{a.d.avg_elapsed_s||0}}s</td>
    </tr>`).join("");

  // Within-run Pass chart
  document.getElementById("passChart").innerHTML = svgSimpleChart({{
    points: metrics,
    xLabelFn: m => `C${{m.cycle}}${{m.in_progress ? "*" : ""}}`,
    yLocFn: m => Number(((m.arms||{{}}).locira||{{}}).pass_rate || 0),
    yCtlFn: skipCtl ? null : (m => Number(((m.arms||{{}}).control||{{}}).pass_rate || 0)),
    unit: "%",
    maxOverride: 100,
    ctlName: effOppLabel,
    higherIsBetter: true,
    refLine: (skipCtl && stockBaseline) ? {{ value: Number(stockBaseline.control_pass_rate||0), label: `Stock ${{Number(stockBaseline.control_pass_rate||0).toFixed(0)}}%`, sublabel: `Hermes Stock (R${{stockBaseline.run_number}})` }} : null,
    explain: "Exam pass rate (%) at this study checkpoint. Higher means more held-out tasks passed cleanly.",
    tipMetaFn: (m) => {{
      const la = (m.arms||{{}}).locira || {{}};
      const ca = (m.arms||{{}}).control || {{}};
      const suffix = m.in_progress ? " (Live in progress)" : "";
      return {{
        title: (m.cycle === 0 ? "Cycle 0 — Baseline Exam (before study)" : `Cycle ${{m.cycle}} — Exam after ${{m.cycle}} study cycles`) + suffix,
        locVal: `${{Number(la.pass_rate||0).toFixed(1)}}% (${{la.passed||0}}/${{la.total||0}} passed)`,
        ctlVal: skipCtl ? null : `${{Number(ca.pass_rate||0).toFixed(1)}}% (${{ca.passed||0}}/${{ca.total||0}} passed)`,
      }};
    }}
  }});

  // Cross-run progression charts (chronological, filtered to completed/active exams & checked runs)
  const eligibleRuns = chronoRuns.filter(r => {{
    const hasData = (Number(r.locira_pass_rate||0) > 0) || (Number(r.control_pass_rate||0) > 0) || (Number(r.latest_cycle||0) > 0) || r.status === "completed";
    if (!hasData) return false;
    if (TRACK_FILTER_ONLY && curTrack && r.track !== curTrack) return false;
    return true;
  }});
  window._ELIGIBLE_GRAPH_RUN_IDS = eligibleRuns.map(r => r.run_id);

  const checksEl = document.getElementById("graphRunChecks");
  if (checksEl) {{
    checksEl.innerHTML = eligibleRuns.map(r => {{
      const chk = !GRAPH_EXCLUDED.has(r.run_id);
      const tag = r.is_live ? "LIVE" : (r.control_memory === "skip" ? "solo" : "stock");
      return `<label class="graph-chip ${{chk ? "" : "unchecked"}}" title="${{esc(r.run_id)}}"><input type="checkbox" ${{chk ? "checked" : ""}} onchange="toggleGraphRun('${{esc(r.run_id)}}', this.checked)" /><span>#${{r.run_number}} (${{tag}})</span></label>`;
    }}).join("") || '<span class="muted" style="font-size:12px;">No completed runs to graph yet.</span>';
  }}

  const chartRuns = eligibleRuns.filter(r => !GRAPH_EXCLUDED.has(r.run_id));
  const emptyChartMsg = '<div class="muted" style="padding:26px;text-align:center;">Check one or more runs above to graph them.</div>';

  document.getElementById("crossPassChart").innerHTML = chartRuns.length ? svgSimpleChart({{
    points: chartRuns,
    xLabelFn: r => `R${{r.run_number}}`,
    yLocFn: r => Number(r.locira_pass_rate || 0),
    yCtlFn: r => r.control_memory === "skip" ? null : Number(r.control_pass_rate || 0),
    unit: "%",
    maxOverride: 100,
    ctlName: effOppLabel,
    higherIsBetter: true,
    refLine: (skipCtl && stockBaseline) ? {{ value: Number(stockBaseline.control_pass_rate||0), label: `Stock ${{Number(stockBaseline.control_pass_rate||0).toFixed(0)}}%`, sublabel: `Hermes Stock (R${{stockBaseline.run_number}})` }} : null,
    explain: "Latest exam score from each run. An upward trend shows memory compounding across runs.",
    tipMetaFn: (r) => ({{
      title: `Run #${{r.run_number}} (${{r.track}} · brain: ${{r.brain_profile}})`,
      locVal: `${{Number(r.locira_pass_rate||0).toFixed(1)}}%`,
      ctlVal: r.control_memory === "skip" ? null : `${{Number(r.control_pass_rate||0).toFixed(1)}}%`,
    }})
  }}) : emptyChartMsg;
  document.getElementById("crossTurnsChart").innerHTML = chartRuns.length ? svgSimpleChart({{
    points: chartRuns,
    xLabelFn: r => `R${{r.run_number}}`,
    yLocFn: r => Number(r.locira_avg_turns || 0),
    yCtlFn: r => r.control_memory === "skip" ? null : Number(r.control_avg_turns || 0),
    unit: "t",
    maxOverride: null,
    ctlName: effOppLabel,
    higherIsBetter: false,
    refLine: (skipCtl && stockBaseline && Number(stockBaseline.control_avg_turns||0) > 0) ? {{ value: Number(stockBaseline.control_avg_turns||0), label: `Stock ${{stockBaseline.control_avg_turns}}t`, sublabel: `Hermes Stock (R${{stockBaseline.run_number}})` }} : null,
    explain: "Average agent turns per exam task. Lower means recalled tactics help solve problems in fewer tries.",
    tipMetaFn: (r) => ({{
      title: `Run #${{r.run_number}} (${{r.track}} · brain: ${{r.brain_profile}})`,
      locVal: `${{r.locira_avg_turns||0}} turns/task`,
      ctlVal: r.control_memory === "skip" ? null : `${{r.control_avg_turns||0}} turns/task`,
    }})
  }}) : emptyChartMsg;

  // Flip matrix
  const recentM = metrics.slice(-10);
  document.getElementById("matrixHead").innerHTML = "<th>Task</th>" + recentM.map(m => `<th>C${{m.cycle}}${{m.in_progress ? "*" : ""}}</th>`).join("");
  const tids = [];
  const seenTid = new Set();
  [...(loc.tasks || []), ...(ctl.tasks || [])].forEach(t => {{
    if (t && t.task_id && !seenTid.has(t.task_id)) {{
      seenTid.add(t.task_id);
      tids.push(t.task_id);
    }}
  }});
  document.getElementById("matrixBody").innerHTML = tids.length ? tids.map(tid => {{
    const cells = recentM.map(m => {{
      const lt = (((m.arms||{{}}).locira||{{}}).tasks||[]).find(x => x.task_id === tid);
      const ct = (((m.arms||{{}}).control||{{}}).tasks||[]).find(x => x.task_id === tid);
      const lc = !lt ? "tie" : (lt.passed ? "pass" : (lt.compile_ok ? "comp" : "fail"));
      const cc = !ct ? "tie" : (ct.passed ? "pass" : (ct.compile_ok ? "comp" : "fail"));
      const lch = !lt ? "…" : (lt.passed ? "P" : (lt.compile_ok ? "C" : "F"));
      const cch = !ct ? "…" : (ct.passed ? "P" : (ct.compile_ok ? "C" : "F"));
      const lDesc = !lt ? "Pending / running..." : `${{lt.passed ? "PASS" : (lt.compile_ok ? "COMPILED" : "FAIL")}} · ${{lt.turns||0}}t · ${{lt.elapsed_s||0}}s`;
      const cDesc = skipCtl ? null : (!ct ? "Pending / running..." : `${{ct.passed ? "PASS" : (ct.compile_ok ? "COMPILED" : "FAIL")}} · ${{ct.turns||0}}t · ${{ct.elapsed_s||0}}s`);
      const cellTip = {{
        title: `${{tid}} (Cycle ${{m.cycle}}${{m.in_progress ? " · Live" : ""}})`,
        locLabel: "Locira",
        locVal: lDesc,
        ctlLabel: oppLabel,
        ctlVal: cDesc,
        note: "P = Passed all checks, C = Compiled only, F = Failed or timed out, … = Still running."
      }};
      const oBadge = skipCtl ? "" : ` <span class="pill ${{cc}}">O:${{cch}}</span>`;
      return `<td data-chart-tip="${{esc(JSON.stringify(cellTip))}}" style="cursor:help;"><span class="pill ${{lc}}">L:${{lch}}</span>${{oBadge}}</td>`;
    }}).join("");
    return `<tr><td class="mono">${{esc(tid)}}</td>${{cells}}</tr>`;
  }}).join("") : '<tr><td class="muted">Waiting for exam tasks...</td></tr>';

  // All-runs chronological or sorted leaderboard
  const displayRuns = RUN_ORDER === "chrono"
    ? chronoRuns
    : [...runs].sort((a,b) => (b.delta_pp - a.delta_pp) || (b.locira_pass_rate - a.locira_pass_rate));

  document.getElementById("allRunsBody").innerHTML = displayRuns.map(r => `
    <tr class="clickable ${{r.run_id===SELECTED_RUN_ID?'selected-row':''}}" onclick="selectRun('${{esc(r.run_id)}}')">
      <td onclick="event.stopPropagation()"><input type="checkbox" ${{( !GRAPH_EXCLUDED.has(r.run_id) ) ? 'checked' : ''}} onchange="toggleGraphRun('${{esc(r.run_id)}}', this.checked)" title="Include this run in Cross-Run charts" /></td>
      <td><strong>#${{r.run_number}}</strong></td>
      <td class="mono">${{esc(r.run_id)}}${{r.is_live ? ' <span class="pill pass">LIVE</span>' : ''}}</td>
      <td>${{esc(r.brain_profile || "fresh")}}</td>
      <td>${{esc(r.control_memory || "none")}}</td>
      <td>${{esc(r.status)}}</td>
      <td>${{r.latest_cycle}}</td>
      <td class="locira"><strong>${{Number(r.locira_pass_rate).toFixed(1)}}%</strong></td>
      <td class="control">${{r.control_memory==='skip' ? '—' : Number(r.control_pass_rate).toFixed(1)+'%'}}</td>
      <td>${{r.control_memory==='skip' ? '—' : (r.delta_pp>0?'+':'')+Number(r.delta_pp).toFixed(1)+' pp'}}</td>
      <td class="mono">${{r.locira_avg_turns||0}} / ${{r.control_memory==='skip' ? '—' : (r.control_avg_turns||0)}}</td>
      <td class="mono">${{r.locira_avg_time||0}}s / ${{r.control_memory==='skip' ? '—' : (r.control_avg_time||0)+'s'}}</td>
      <td><span class="pill ${{r.winner==='locira'?'pass':(r.winner==='control'?'ctlpill':'tie')}}">${{esc(r.winner.toUpperCase())}}</span></td>
      <td>${{r.h2h_record}}</td>
    </tr>`).join("") || '<tr><td colspan="14" class="muted">No saved runs yet.</td></tr>';

  // TAB 2: H2H Stats
  const stTotals = st.study_totals || {{}};
  const locStudy = stTotals.locira || {{}};
  const ctlStudy = stTotals.control || {{}};
  const h2hRows = [
    ["Exam Pass Rate", `${{locRate.toFixed(1)}}% (${{loc.passed||0}}/${{loc.total||0}})`, `${{ctlRate.toFixed(1)}}% (${{ctl.passed||0}}/${{ctl.total||0}})`, `${{Number(deltaPp)>0?'+':''}}${{deltaPp}} pp`],
    ["Compile Rate", `${{pct(loc.compiled||0, loc.total||0)}}% (${{loc.compiled||0}})`, `${{pct(ctl.compiled||0, ctl.total||0)}}% (${{ctl.compiled||0}})`, `${{(loc.compiled||0)-(ctl.compiled||0) >= 0 ? '+' : ''}}${{(loc.compiled||0)-(ctl.compiled||0)}}`],
    ["Gain vs Cycle 0 Baseline", `${{Number(locGain)>0?'+':''}}${{locGain}} pp`, `${{Number(ctlGain)>0?'+':''}}${{ctlGain}} pp`, `${{(Number(locGain)-Number(ctlGain))>0?'+':''}}${{(Number(locGain)-Number(ctlGain)).toFixed(1)}} pp`],
    ["Task H2H Wins / Both Pass / Both Fail", `${{rec.locira_wins||0}} solo wins`, `${{rec.control_wins||0}} solo wins`, `Both Pass: ${{rec.both_pass||0}} · Both Fail: ${{rec.both_fail||0}}`],
    ["Total Turns / Avg Turns per Task", `${{loc.total_turns||0}} (${{loc.avg_turns||0}}/task)`, `${{ctl.total_turns||0}} (${{ctl.avg_turns||0}}/task)`, `${{Number(h2h.delta_turns||0)>0?'+':''}}${{h2h.delta_turns||0}} turns/task`],
    ["Tool Calls (Total / Avg)", `${{loc.total_tool_calls||0}} (${{loc.avg_tool_calls||0}}/task)`, `${{ctl.total_tool_calls||0}} (${{ctl.avg_tool_calls||0}}/task)`, `${{(loc.total_tool_calls||0)-(ctl.total_tool_calls||0)}}`],
    ["Input Tokens (Exam)", fmtNum(loc.input_tokens), fmtNum(ctl.input_tokens), fmtNum((loc.input_tokens||0)-(ctl.input_tokens||0))],
    ["Output Tokens (Exam)", fmtNum(loc.output_tokens), fmtNum(ctl.output_tokens), fmtNum((loc.output_tokens||0)-(ctl.output_tokens||0))],
    ["Reasoning Tokens (Exam)", fmtNum(loc.reasoning_tokens), fmtNum(ctl.reasoning_tokens), fmtNum((loc.reasoning_tokens||0)-(ctl.reasoning_tokens||0))],
    ["Cache Read Tokens (Exam)", fmtNum(loc.cache_read_tokens), fmtNum(ctl.cache_read_tokens), fmtNum((loc.cache_read_tokens||0)-(ctl.cache_read_tokens||0))],
    ["Total Exam Tokens (Avg/Task)", `${{fmtNum(loc.total_tokens)}} (${{fmtNum(loc.avg_tokens_per_task)}})`, `${{fmtNum(ctl.total_tokens)}} (${{fmtNum(ctl.avg_tokens_per_task)}})`, fmtNum(h2h.delta_tokens||0)],
    ["Cumulative Study Tokens (Turns)", `${{fmtNum(locStudy.total_tokens)}} (${{locStudy.turns||0}} turns)`, `${{fmtNum(ctlStudy.total_tokens)}} (${{ctlStudy.turns||0}} turns)`, fmtNum((locStudy.total_tokens||0)-(ctlStudy.total_tokens||0))],
    ["Avg Output Speed (TPS)", `${{loc.avg_output_tps||0}} tok/s (peak ${{loc.peak_output_tps||0}})`, `${{ctl.avg_output_tps||0}} tok/s (peak ${{ctl.peak_output_tps||0}})`, `${{Number(h2h.delta_tps||0)>0?'+':''}}${{h2h.delta_tps||0}} tok/s`],
    ["Total / Avg Exam Time", `${{loc.total_elapsed_s||0}}s (${{loc.avg_elapsed_s||0}}s/task)`, `${{ctl.total_elapsed_s||0}}s (${{ctl.avg_elapsed_s||0}}s/task)`, `${{(Number(loc.avg_elapsed_s||0)-Number(ctl.avg_elapsed_s||0)).toFixed(2)}}s/task`],
  ];
  document.getElementById("h2hSummaryBody").innerHTML = h2hRows.map(r => `<tr><td><strong>${{r[0]}}</strong></td><td class="locira">${{r[1]}}</td><td class="control">${{r[2]}}</td><td class="mono">${{r[3]}}</td></tr>`).join("");

  document.getElementById("tierBars").innerHTML = ["1","2","3"].map(t => {{
    const lt = (loc.by_tier||{{}})[t] || {{passed:0,total:0}};
    const ct = (ctl.by_tier||{{}})[t] || {{passed:0,total:0}};
    const lp = pct(lt.passed, lt.total), cp = pct(ct.passed, ct.total);
    return `<div class="tier-row"><div class="muted"><strong>Tier ${{t}}</strong></div><div>
      <div class="bar-wrap"><div class="bar locira-bg" style="width:${{lp}}%"></div><span>Locira ${{lp}}% (${{lt.passed}}/${{lt.total}})</span></div>
      <div class="bar-wrap"><div class="bar control-bg" style="width:${{cp}}%"></div><span>${{esc(oppLabel)}} ${{cp}}% (${{ct.passed}}/${{ct.total}})</span></div>
    </div></div>`;
  }}).join("");

  document.getElementById("effTurnsChart").innerHTML = svgSimpleChart({{
    points: metrics,
    xLabelFn: m => `C${{m.cycle}}${{m.in_progress ? "*" : ""}}`,
    yLocFn: m => Number(((m.arms||{{}}).locira||{{}}).avg_turns || 0),
    yCtlFn: skipCtl ? null : (m => Number(((m.arms||{{}}).control||{{}}).avg_turns || 0)),
    unit: "t",
    maxOverride: null,
    ctlName: effOppLabel,
    higherIsBetter: false,
    refLine: (skipCtl && stockBaseline && Number(stockBaseline.control_avg_turns||0) > 0) ? {{ value: Number(stockBaseline.control_avg_turns||0), label: `Stock ${{stockBaseline.control_avg_turns}}t`, sublabel: `Hermes Stock (R${{stockBaseline.run_number}})` }} : null,
    explain: "Average LLM/tool turns per exam task at each cycle. Fewer turns means less trial-and-error.",
  }});
  document.getElementById("effTpsChart").innerHTML = svgSimpleChart({{
    points: metrics,
    xLabelFn: m => `C${{m.cycle}}${{m.in_progress ? "*" : ""}}`,
    yLocFn: m => Number(((m.arms||{{}}).locira||{{}}).avg_output_tps || 0),
    yCtlFn: skipCtl ? null : (m => Number(((m.arms||{{}}).control||{{}}).avg_output_tps || 0)),
    unit: " tok/s",
    maxOverride: null,
    ctlName: effOppLabel,
    higherIsBetter: true,
    refLine: (skipCtl && stockBaseline && Number(stockBaseline.control_tps||0) > 0) ? {{ value: Number(stockBaseline.control_tps||0), label: `Stock ${{stockBaseline.control_tps}}`, sublabel: `Hermes Stock (R${{stockBaseline.run_number}})` }} : null,
    explain: "Output tokens per second delivered by your LLM during this exam cycle.",
  }});

  const lTasksMap = Object.fromEntries((loc.tasks || []).map(x => [x.task_id, x]));
  const cTasksMap = Object.fromEntries((ctl.tasks || []).map(x => [x.task_id, x]));
  document.getElementById("perTaskBody").innerHTML = tids.map(tid => {{
    const lt = lTasksMap[tid];
    const ct = cTasksMap[tid];
    const w = (h2h.per_task_winner || {{}})[tid] || "tie";
    const lp = !lt ? "tie" : (lt.passed ? "pass" : (lt.compile_ok ? "comp" : "fail"));
    const cp = !ct ? "tie" : (ct.passed ? "pass" : (ct.compile_ok ? "comp" : "fail"));
    const lLabel = !lt ? "PENDING" : (lt.passed ? "PASS" : (lt.compile_ok ? "COMP" : "FAIL"));
    const cLabel = !ct ? "PENDING" : (ct.passed ? "PASS" : (ct.compile_ok ? "COMP" : "FAIL"));
    const tierNum = (lt && lt.tier) || (ct && ct.tier) || 0;
    return `<tr>
      <td class="mono">${{esc(tid)}}</td>
      <td>${{tierNum ? "T" + tierNum : "—"}}</td>
      <td><span class="pill ${{w==='locira'?'pass':(w==='control'?'ctlpill':'tie')}}">${{w.toUpperCase()}}</span></td>
      <td><span class="pill ${{lp}}" title="${{esc((lt && lt.error_summary)||'')}}">${{lLabel}}</span></td>
      <td>${{lt ? (lt.turns||0) : "—"}}</td>
      <td class="mono">${{lt ? `${{fmtNum(lt.input_tokens)}} / ${{fmtNum(lt.output_tokens)}}` : "—"}}</td>
      <td>${{lt ? (lt.output_tps||0) : "—"}}</td>
      <td>${{lt ? `${{lt.elapsed_s||0}}s` : "—"}}</td>
      <td><span class="pill ${{cp}}" title="${{esc((ct && ct.error_summary)||'')}}">${{cLabel}}</span></td>
      <td>${{ct ? (ct.turns||0) : "—"}}</td>
      <td class="mono">${{ct ? `${{fmtNum(ct.input_tokens)}} / ${{fmtNum(ct.output_tokens)}}` : "—"}}</td>
      <td>${{ct ? (ct.output_tps||0) : "—"}}</td>
      <td>${{ct ? `${{ct.elapsed_s||0}}s` : "—"}}</td>
    </tr>`;
  }}).join("") || '<tr><td colspan="13" class="muted">No task-level exam results yet.</td></tr>';

  // TAB 3: Brain & Logs
  document.getElementById("brainKpis").innerHTML = `
    <div class="card"><div class="kpi-title">Memory Graph (${{esc(st.brain_profile || "main")}}) ${{infoTip("Total memories (facts, rules, playbooks, warnings) and semantic links across topics.")}}</div><div class="kpi-val">${{brain.items||0}} items</div><div class="kpi-sub">${{brain.links||0}} links across ${{brain.topics||0}} topics</div></div>
    <div class="card"><div class="kpi-title">Mastery Gate ${{infoTip("Lessons start as Candidate, move to Probationary after 2+ wins, Graduate to Permanent after meeting all mastery rules, or Quarantine if trust drops.")}}</div><div class="kpi-val">${{lessons.graduated||0}} grad</div><div class="kpi-sub">Cand: ${{lessons.candidate||0}} · Prob: ${{lessons.probationary||0}} · Quar: ${{lessons.quarantined||0}}</div></div>
    <div class="card"><div class="kpi-title">Curiosity Pokes ${{infoTip("Autonomous research questions Locira investigates between practice tasks to fill knowledge gaps.")}}</div><div class="kpi-val">${{brain.pokes_done||0}} done</div><div class="kpi-sub">Open: ${{brain.pokes_open||0}} · Seeds: ${{brain.queued_seeds||0}} · Discoveries: ${{brain.discoveries_count||0}}</div></div>
    <div class="card"><div class="kpi-title">Amygdala &amp; ONNX ${{infoTip("Amygdala stores failure warnings to avoid repeating mistakes. ONNX Active means CPU semantic embeddings and reranking are running.")}}</div><div class="kpi-val">${{brain.warnings||0}} warn</div><div class="kpi-sub">ONNX Active: ${{brain.onnx_active ? 'True' : 'False'}}</div></div>`;

  const sh = (st.study_history || []).slice().reverse().slice(0, 20);
  document.getElementById("studyBody").innerHTML = sh.map(s => `
    <tr>
      <td class="mono">#${{s.cycle}}</td>
      <td class="mono">${{esc(s.task_id)}}</td>
      <td><span class="pill ${{s.locira_passed?'pass':'fail'}}">${{s.locira_passed?'PASS':'FAIL'}}</span></td>
      <td>${{(s.control_passed===null||s.control_passed===undefined)?'<span class="muted">—</span>':`<span class="pill ${{s.control_passed?'pass':'fail'}}">${{s.control_passed?'PASS':'FAIL'}}</span>`}}</td>
      <td class="mono">${{fmtNum(s.locira_tokens)}} / ${{s.locira_turns||0}}t</td>
      <td class="mono">${{fmtNum(s.control_tokens)}} / ${{s.control_turns||0}}t</td>
      <td class="muted">${{esc(s.locira_action||'-')}}${{s.sleep_ran?' + sleep':''}}</td>
    </tr>`).join("") || '<tr><td colspan="7" class="muted">No practice cycles yet.</td></tr>';

  const discs = (brain.recent_discoveries || []).slice().reverse();
  document.getElementById("discList").innerHTML = discs.map(d =>
    `<li><span class="badge">${{esc(d.topic||'research')}}</span> ${{esc(d.title)}}</li>`
  ).join("") || '<li class="muted">No self-researched discoveries yet.</li>';

  document.getElementById("logBox").textContent = DATA.log_tail || "No live log available.";
}}

async function refresh() {{
  try {{
    if (DATA.control_enabled) {{
      const rRuns = await fetch('/api/runs', {{cache: 'no-store'}});
      if (rRuns.ok) {{
        const runsPayload = await rRuns.json();
        DATA.runs = runsPayload.runs || [];
        DATA.active_run_id = runsPayload.active_run_id || "";
        DATA.sleep_running = !!runsPayload.sleep_running;
        if (runsPayload.brains) DATA.brains = runsPayload.brains;
        const selectedExists = !!SELECTED_RUN_ID && DATA.runs.some(x => x.run_id === SELECTED_RUN_ID);
        if (!selectedExists) {{
          USER_PINNED_RUN = false;
          SELECTED_RUN_ID = (DATA.active_run_id && DATA.runs.some(x => x.run_id === DATA.active_run_id))
            ? DATA.active_run_id
            : (DATA.runs.length ? DATA.runs[DATA.runs.length - 1].run_id : "");
        }} else if (!USER_PINNED_RUN && DATA.active_run_id && DATA.active_run_id !== SELECTED_RUN_ID && DATA.runs.some(x => x.run_id === DATA.active_run_id)) {{
          SELECTED_RUN_ID = DATA.active_run_id;
        }}
        if (SELECTED_RUN_ID) {{
          const rRun = await fetch('/api/run/' + encodeURIComponent(SELECTED_RUN_ID), {{cache: 'no-store'}});
          if (rRun.ok) {{
            const rp = await rRun.json();
            DATA.state = rp.state || {{}};
            DATA.metrics = rp.metrics || [];
            DATA.log_tail = rp.log_tail || "";
          }}
        }}
      }}
    }} else {{
      const r = await fetch('/api/state', {{cache: 'no-store'}});
      if (r.ok) {{
        const d = await r.json();
        DATA.state = d.state || DATA.state;
        DATA.metrics = d.metrics || DATA.metrics;
      }}
    }}
    render();
  }} catch (_) {{}}
}}

async function selectRun(runId) {{
  SELECTED_RUN_ID = runId;
  USER_PINNED_RUN = !DATA.active_run_id || runId !== DATA.active_run_id;
  await refresh();
  window.scrollTo({{ top: 0, behavior: "smooth" }});
}}

async function startRun() {{
  const msg = document.getElementById("ctrlMsg");
  msg.textContent = "Starting...";
  const payload = {{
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
    exam_subset: Number(document.getElementById("inExamSubset").value || 0),
    web_min_interval: Number(document.getElementById("inWebGap").value || 25),
    web_max_per_hour: Number(document.getElementById("inWebHour").value || 24),
    web_max_per_session: Number(document.getElementById("inWebSess").value || 3),
    serialize_llm: document.getElementById("inSerialize").checked,
  }};
  const r = await fetch('/api/start', {{method: 'POST', headers: {{'Content-Type': 'application/json'}}, body: JSON.stringify(payload)}});
  const res = await r.json();
  msg.textContent = res.ok ? `Started run ${{res.run_id}} (PID ${{res.pid}})` : `Error: ${{res.error || 'failed'}}`;
  if (res.run_id) {{
    USER_PINNED_RUN = false;
    SELECTED_RUN_ID = res.run_id;
  }}
  await refresh();
}}

function toggleArenaSleepExpand() {{
  const box = document.getElementById("sleepLiveLog");
  const btn = document.getElementById("btnExpandArenaSleep");
  if (!box) return;
  const expanded = box.style.maxHeight === "78vh";
  box.style.maxHeight = expanded ? "260px" : "78vh";
  if (btn) btn.textContent = expanded ? "⤢ Expand" : "▾ Compact";
}}

function openArenaSleepPopout() {{
  const w = window.open("", "arena-sleep-log", "width=1100,height=780,resizable=yes,scrollbars=yes");
  if (!w) {{
    alert("Popup blocked — please allow popups for this page.");
    return;
  }}
  const baseUrl = window.location.origin;
  const html = `<!doctype html><html><head><meta charset="utf-8"><title>Arena Sleep &amp; Dream Terminal</title>
  <style>
    body{{margin:0;background:#070b14;color:#e2e8f0;font-family:system-ui,sans-serif;display:flex;flex-direction:column;height:100vh;}}
    .bar{{display:flex;align-items:center;justify-content:space-between;gap:10px;padding:10px 14px;background:#0f172a;border-bottom:1px solid #334155;font-size:13px;}}
    .tools{{display:flex;align-items:center;gap:8px;}}
    button{{background:#1e293b;color:#e2e8f0;border:1px solid #475569;border-radius:6px;padding:4px 10px;cursor:pointer;font-size:12px;}}
    button:hover{{background:#334155;}}
    pre{{flex:1;margin:0;padding:14px 16px;overflow:auto;font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;font-size:13px;line-height:1.5;white-space:pre-wrap;word-break:break-word;}}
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
    document.getElementById("fdn").onclick = () => {{ fs = Math.max(10, fs - 1); out.style.fontSize = fs + "px"; }};
    document.getElementById("fup").onclick = () => {{ fs = Math.min(24, fs + 1); out.style.fontSize = fs + "px"; }};
    document.getElementById("cpy").onclick = () => {{ navigator.clipboard && navigator.clipboard.writeText(out.textContent || ""); }};
    async function tick() {{
      try {{
        const r = await fetch(${{JSON.stringify(baseUrl)}} + "/api/sleep/log", {{cache:"no-store"}});
        if (r.ok) {{
          const d = await r.json();
          const near = (out.scrollHeight - out.scrollTop - out.clientHeight) < 40;
          out.textContent = d.log || "No sleep output yet.";
          st.textContent = d.running ? "LIVE · RUNNING" : (d.error ? "ERROR" : "FINISHED");
          if (auto.checked && near) out.scrollTop = out.scrollHeight;
        }}
      }} catch (_) {{ st.textContent = "Disconnected"; }}
      setTimeout(tick, 1200);
    }}
    tick();
  <\\/script></body></html>`;
  w.document.open();
  w.document.write(html);
  w.document.close();
}}

async function pollSleepLog() {{
  window._SLEEP_POLL_ACTIVE = true;
  const card = document.getElementById("sleepLiveCard");
  const box = document.getElementById("sleepLiveLog");
  const badge = document.getElementById("sleepLiveBadge");
  const msg = document.getElementById("ctrlMsg");
  if (card) card.style.display = "block";
  try {{
    while (true) {{
      const r = await fetch('/api/sleep/log', {{cache: 'no-store'}});
      if (!r.ok) break;
      const d = await r.json();
      if (badge) {{
        badge.textContent = d.running ? "SLEEPING / DREAMING…" : (d.error ? "ERROR" : "DONE");
      }}
      if (box) {{
        const nearBottom = (box.scrollHeight - box.scrollTop - box.clientHeight) < 36;
        box.textContent = d.log || "Starting Sleep & Dreaming container…";
        if (nearBottom) box.scrollTop = box.scrollHeight;
      }}
      if (!d.running) {{
        DATA.sleep_running = false;
        if (d.error) {{
          msg.textContent = `Sleep error: ${{d.error}}`;
        }} else if (d.result) {{
          const tel = d.result.telemetry || {{}};
          msg.textContent = `Sleep complete in ${{d.result.elapsed_s || 0}}s — items=${{tel.items||0}}, discoveries=${{tel.discoveries_count||0}}`;
        }} else {{
          msg.textContent = "Sleep & Dream complete.";
        }}
        await refresh();
        break;
      }}
      await new Promise(resolve => setTimeout(resolve, 1500));
    }}
  }} finally {{
    window._SLEEP_POLL_ACTIVE = false;
  }}
}}

async function sleepNow() {{
  const msg = document.getElementById("ctrlMsg");
  msg.textContent = "Starting Sleep, Dreaming & Backup on persistent brain...";
  const payload = {{
    track: document.getElementById("inTrack").value,
    brain_profile: document.getElementById("inBrain").value,
    model: document.getElementById("inModel").value.trim(),
    reasoning: document.getElementById("inReasoning").value,
    locira_endpoint: document.getElementById("inLocEp").value.trim(),
  }};
  const r = await fetch('/api/sleep', {{method: 'POST', headers: {{'Content-Type': 'application/json'}}, body: JSON.stringify(payload)}});
  const res = await r.json();
  if (res.ok) {{
    DATA.sleep_running = true;
    render();
    msg.textContent = `Sleep & Dream running on ${{res.brain_profile}} (${{res.track}}) — watch live log below (or 3D Brain :8791)...`;
    pollSleepLog();
  }} else {{
    msg.textContent = `Sleep error: ${{res.error || 'failed'}}`;
  }}
}}

async function stopRun() {{
  const msg = document.getElementById("ctrlMsg");
  const btnStop = document.getElementById("btnStop");
  const btnQuick = document.getElementById("btnQuickStop");
  if (btnStop) btnStop.disabled = true;
  if (btnQuick) btnQuick.disabled = true;
  msg.textContent = "Stopping test & cleaning up containers...";
  try {{
    const r = await fetch('/api/stop', {{method: 'POST'}});
    const res = await r.json();
    USER_PINNED_RUN = false;
    await refresh();
    msg.textContent = res.ok ? "Test stopped cleanly — ready to Sleep or Start a new test." : `Stop: ${{res.error || 'done'}}`;
  }} finally {{
    if (btnQuick) btnQuick.disabled = false;
  }}
}}

render();
setInterval(refresh, 3000);
</script>
</body>
</html>
"""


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
