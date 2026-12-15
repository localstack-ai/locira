#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BRAINS_DIR="$SCRIPT_DIR/brains"

stop_one() {
  local pid_file="$1"
  local slug
  slug="$(basename "$(dirname "$pid_file")")"
  local pid
  pid="$(tr -d '[:space:]' < "$pid_file" || true)"
  if [[ -z "$pid" ]]; then
    rm -f "$pid_file"
    return
  fi
  if kill -0 "$pid" 2>/dev/null; then
    echo "Stopping '$slug' trainer (PID $pid)..."
    kill -TERM "$pid"
    for _ in $(seq 1 20); do
      if ! kill -0 "$pid" 2>/dev/null; then
        break
      fi
      sleep 0.5
    done
    if kill -0 "$pid" 2>/dev/null; then
      echo "Force stopping '$slug' (PID $pid)..."
      kill -KILL "$pid" 2>/dev/null || true
    fi
    echo "Stopped '$slug'."
  else
    echo "Trainer '$slug' (PID $pid) is not running; cleaning stale pidfile."
  fi
  rm -f "$pid_file"
}

if [[ $# -ge 1 ]]; then
  TARGET="$BRAINS_DIR/$1/trainer.pid"
  if [[ -f "$TARGET" ]]; then
    stop_one "$TARGET"
  else
    echo "No active trainer pidfile for '$1'."
  fi
else
  found=0
  for pf in "$BRAINS_DIR"/*/trainer.pid; do
    [[ -e "$pf" ]] || continue
    found=1
    stop_one "$pf"
  done
  if [[ "$found" -eq 0 ]]; then
    echo "No active brain trainers running."
  fi
fi
