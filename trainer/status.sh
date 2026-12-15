#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BRAINS_DIR="$SCRIPT_DIR/brains"
PACKS_DIR="$SCRIPT_DIR/packs"

show_one() {
  local dir="$1"
  local slug
  slug="$(basename "$dir")"
  local pid_file="$dir/trainer.pid"
  local state_file="$dir/state.json"
  local log_file="$dir/trainer.log"
  local pack_file="$PACKS_DIR/$slug.ctxpack"

  local status="stopped"
  local pid=""
  if [[ -f "$pid_file" ]]; then
    pid="$(tr -d '[:space:]' < "$pid_file" || true)"
    if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
      status="RUNNING (PID $pid)"
    else
      status="stopped (stale pid $pid)"
    fi
  fi

  echo "=== Brain Trainer: $slug ==="
  echo "Status: $status"
  if [[ -f "$state_file" ]]; then
    python3 - "$state_file" <<'PY'
import json, sys
s = json.load(open(sys.argv[1]))
st = s.get("last_stats") or {}
plug = s.get("last_plug") or {}
print(f"Cycles: {s.get('cycle', 0)} | Modules covered: {len(s.get('covered_modules') or [])} | Total study: {s.get('total_study_secs', 0)}s")
print(f"Sub-brain items: {st.get('items', 0)} | Links: {st.get('links', 0)} | Regions: {st.get('by_region', {})}")
if plug and not plug.get("skipped"):
    print(f"Main brain plug ({plug.get('mode', 'sub-brain')}): last +{plug.get('imported', 0)} new, {plug.get('skipped', 0)} skipped")
PY
  fi
  if [[ -f "$pack_file" ]]; then
    local size
    size="$(du -h "$pack_file" | cut -f1)"
    echo "Pack:   $pack_file ($size)"
  fi
  if [[ -f "$log_file" ]]; then
    echo "--- Recent Log ---"
    tail -n 12 "$log_file"
  fi
  echo ""
}

if [[ $# -ge 1 ]]; then
  if [[ -d "$BRAINS_DIR/$1" ]]; then
    show_one "$BRAINS_DIR/$1"
  else
    echo "No trainer directory found for '$1'."
  fi
else
  found=0
  for d in "$BRAINS_DIR"/*; do
    [[ -d "$d" ]] || continue
    found=1
    show_one "$d"
  done
  if [[ "$found" -eq 0 ]]; then
    echo "No brain trainers initialized yet."
  fi
fi
