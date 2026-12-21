# Sandboxed Self-Improvement Lab

Runs isolated Docker Hermes containers (`control` vs. `locira`, or Locira-only) with web search, deterministic verifiers, and held-out exams.

<p align="center"><img src="../docs/assets/locira-arena-dashboard.png" alt="Arena Dashboard" width="95%" /></p>

Latest report: [Lean 4 Arena Results](../benchmarks/LEAN4_ARENA_RESULTS.md).

## Quick Start

```bash
./lab/build.sh zig-latest
python3 lab/tracks/zig-latest/reference_check.py
./lab/ui.sh                # Web UI on http://127.0.0.1:8790 (3D brain on :8791)
# or direct CLI loop:
./lab/start.sh zig-latest
```

Stop cleanly with `Ctrl+C` or `./lab/stop.sh`.

## Useful Flags

```bash
./lab/start.sh zig-latest --max-cycles 1 --eval-every 1 --sleep-every 1 --exam-subset 3
./lab/start.sh zig-latest --model Inkling-2-Mini-IQ4R --serialize-llm
```

## Safety
- Runs as non-root `labuser` with `--cap-drop=ALL`, `no-new-privileges`, `--memory=6g`, `--cpus=4`.
- Host `~/.hermes` and `~/.locira` are never mounted. Held-out exams stay on the host.
- Add new tracks under `lab/tracks/<track>/` (`Dockerfile.track`, `track.json`, `seeds.json`, `practice_tasks.json`, `exam_tasks.json`, `verify.py`, `reference_check.py`).
