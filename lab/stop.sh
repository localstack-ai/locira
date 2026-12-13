#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PID_FILE="$SCRIPT_DIR/runs/current.pid"
RUN_FILE="$SCRIPT_DIR/runs/current_run.txt"

if [[ -f "$PID_FILE" ]]; then
  PID="$(cat "$PID_FILE" 2>/dev/null || true)"
  if [[ -n "$PID" ]] && kill -0 "$PID" 2>/dev/null; then
    echo "[lab/stop] Stopping orchestrator PID $PID..."
    kill -TERM -- "-$PID" 2>/dev/null || true
    kill -TERM "$PID" 2>/dev/null || true
    for _ in $(seq 1 20); do
      if ! kill -0 "$PID" 2>/dev/null; then
        break
      fi
      sleep 0.25
    done
    if kill -0 "$PID" 2>/dev/null; then
      kill -KILL -- "-$PID" 2>/dev/null || true
      kill -KILL "$PID" 2>/dev/null || true
    fi
  fi
fi
rm -f "$PID_FILE" "$RUN_FILE"

CIDS="$(docker ps -aq --filter 'label=locira-lab=true' || true)"
if [[ -n "$CIDS" ]]; then
  echo "[lab/stop] Removing lab containers..."
  docker rm -f $CIDS >/dev/null
else
  echo "[lab/stop] No running lab containers."
fi
