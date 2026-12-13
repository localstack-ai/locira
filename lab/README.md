# Sandboxed Side-by-Side Hermes + Locira Self-Improvement Lab

Runs two identical, strictly sandboxed single-agent Hermes containers (`control` vs. `locira`) side-by-side against your local LLM (`Qwen4-35B-A3B-Unbound`), with live web search (`ddgs`), deterministic ground-truth verification, and held-out closed-book exams.

<p align="center">
  <img src="../docs/assets/locira-arena-dashboard.png" alt="Locira Sandboxed Self-Improvement Arena Dashboard" width="100%" />
</p>

- **Latest Verified Benchmark Report:** [Sandboxed Lean 4 Arena Results](../benchmarks/LEAN4_ARENA_RESULTS.md) ([Scorecard JSON](../benchmarks/lean4_arena_scorecard.json))

## Quick Start

```bash
# 1. Build base + track container image
./lab/build.sh zig-latest

# 2. Verify all 22 track harnesses against the exact installed compiler
python3 lab/tracks/zig-latest/reference_check.py

# 3. Option A — Persistent Arena Web UI (Live Leaderboard, H2H Stats, Start/Stop Controls)
./lab/ui.sh

#    Option B — Direct CLI non-stop self-improvement loop (runs until Ctrl+C or ./lab/stop.sh)
./lab/start.sh zig-latest
```

- **Live Scientific Dashboard:** `http://127.0.0.1:8790/`
- **Live 3D Locira Brain Visualizer:** `http://127.0.0.1:8791/`
- **Stop cleanly anytime:** `Ctrl+C` or `./lab/stop.sh`

## Useful Options

```bash
# Quick 1-cycle smoke test on first 3 held-out exam tasks
./lab/start.sh zig-latest --max-cycles 1 --eval-every 1 --sleep-every 1 --exam-subset 3

# Run Inkling-2-Mini-IQ4R via shared local endpoint
./lab/start.sh zig-latest --model Inkling-2-Mini-IQ4R

# Run true dual-GPU side-by-side (e.g. 1 copy of Inkling-2-Mini-IQ4R on GPU 0 :8001, 1 copy on GPU 1 :8002)
./lab/start.sh zig-latest --model Inkling-2-Mini-IQ4R \
  --control-endpoint http://host.docker.internal:8001/v1 \
  --locira-endpoint http://host.docker.internal:8002/v1

# Serialize LLM turns if your local GPU prefers 1 concurrent generation
./lab/start.sh zig-latest --serialize-llm

# Customize DuckDuckGo web search rate limits (shared across both containers)
./lab/start.sh zig-latest --web-min-interval 25 --web-max-per-hour 24 --web-max-per-session 3
```

## Sandboxing Guarantees

- Non-root `labuser` inside Docker with `--cap-drop=ALL`, `--security-opt=no-new-privileges:true`, `--memory=6g`, `--cpus=4`.
- Host `~/.hermes` and `~/.locira` are never mounted or visible inside either container.
- Locira ONNX models are mounted read-only (`/opt/locira-models:ro`); container brain state persists only in `lab/runs/<run_id>/<arm>/`.
- Held-out exam tasks (`exam_tasks.json`) stay strictly on the host and are piped one task at a time to an ephemeral directory.

## Adding New Tracks (`lean4`, `typst`, `bot-arena`, `ngspice`, `verilog`)

Create `lab/tracks/<track>/` with:
1. `Dockerfile.track` (`FROM locira-hermes-lab-base:latest`, install compiler/simulator, copy `track.json`, `seeds.json`, `practice_tasks.json`, `verify.py` into `/opt/track/`).
2. `track.json`, `seeds.json`, `practice_tasks.json`, `exam_tasks.json`, `verify.py`, and `reference_check.py`.
3. Build and run: `./lab/build.sh <track> && ./lab/start.sh <track>`.
