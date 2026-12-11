#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
LOCIRA_HOME_DIR="${LOCIRA_HOME:-$HOME/.locira}"
HOST="127.0.0.1"
PORT="8777"
BACKGROUND=0
WITH_LAB=0
ACTION="start"
LAB_ARGS=()

while [[ $# -gt 0 ]]; do
  case "$1" in
    --background|-d) BACKGROUND=1; shift ;;
    --with-lab) WITH_LAB=1; shift ;;
    --status) ACTION="status"; shift ;;
    --stop) ACTION="stop"; shift ;;
    --host) HOST="$2"; shift 2 ;;
    --port) PORT="$2"; shift 2 ;;
    --help|-h)
      cat <<'EOF'
Usage: scripts/start-locira.sh [OPTIONS]
  --background, -d   Start Locira 3D Living Brain UI in background & print chosen URL
  --with-lab         Also start the HTML Small-Model Learning Lab dashboard (:8788+)
  --host HOST        Bind host (default 127.0.0.1)
  --port PORT        Starting port (default 8777, auto-tries 8777..8797 for free port)
  --status           Show running status from ~/.locira/ui-runtime.json
  --stop             Cleanly stop Locira UI (and Learning Lab if started via script)
EOF
      exit 0
      ;;
    *) LAB_ARGS+=("$1"); shift ;;
  esac
done

resolve_bin() {
  if [[ -n "${LOCIRA_BIN:-}" && -x "${LOCIRA_BIN}" ]]; then
    echo "$LOCIRA_BIN"
  elif [[ -x "$REPO_DIR/target/release/locira" ]]; then
    echo "$REPO_DIR/target/release/locira"
  elif command -v locira >/dev/null 2>&1; then
    command -v locira
  else
    echo "Building locira release binary..." >&2
    (cd "$REPO_DIR" && cargo build --release --bin locira)
    echo "$REPO_DIR/target/release/locira"
  fi
}

mkdir -p "$LOCIRA_HOME_DIR"
RT_FILE="$LOCIRA_HOME_DIR/ui-runtime.json"
PID_FILE="$LOCIRA_HOME_DIR/locira-ui.pid"
LAB_PID_FILE="$LOCIRA_HOME_DIR/lab.pid"

if [[ "$ACTION" == "status" ]]; then
  if [[ -f "$RT_FILE" ]]; then
    python3 -c '
import json, os, sys
from pathlib import Path
rt = json.loads(Path(sys.argv[1]).read_text())
pid = int(rt.get("pid", 0))
alive = False
if pid > 0:
    try:
        os.kill(pid, 0)
        alive = True
    except OSError:
        alive = False
status = "RUNNING" if alive else "STOPPED (stale runtime file)"
url = rt.get("url")
print(f"Locira UI: {status} | URL: {url} | PID: {pid}")
' "$RT_FILE"
  else
    echo "Locira UI: STOPPED (no $RT_FILE)"
  fi
  if [[ -f "$LAB_PID_FILE" ]]; then
    LPID="$(cat "$LAB_PID_FILE" 2>/dev/null || true)"
    if [[ -n "$LPID" ]] && kill -0 "$LPID" 2>/dev/null; then
      echo "Learning Lab: RUNNING (PID $LPID)"
    else
      echo "Learning Lab: STOPPED"
    fi
  fi
  exit 0
fi

if [[ "$ACTION" == "stop" ]]; then
  if [[ -f "$PID_FILE" ]]; then
    PID="$(cat "$PID_FILE" 2>/dev/null || true)"
    if [[ -n "$PID" ]] && kill -0 "$PID" 2>/dev/null; then
      kill "$PID" 2>/dev/null || true
      echo "Stopped Locira UI (PID $PID)"
    fi
    rm -f "$PID_FILE"
  elif [[ -f "$RT_FILE" ]]; then
    PID="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("pid",""))' "$RT_FILE" 2>/dev/null || true)"
    if [[ -n "$PID" ]] && kill -0 "$PID" 2>/dev/null; then
      kill "$PID" 2>/dev/null || true
      echo "Stopped Locira UI (PID $PID)"
    fi
  fi
  rm -f "$RT_FILE"
  if [[ -f "$LAB_PID_FILE" ]]; then
    LPID="$(cat "$LAB_PID_FILE" 2>/dev/null || true)"
    if [[ -n "$LPID" ]] && kill -0 "$LPID" 2>/dev/null; then
      kill "$LPID" 2>/dev/null || true
      echo "Stopped Learning Lab (PID $LPID)"
    fi
    rm -f "$LAB_PID_FILE"
  fi
  exit 0
fi

BIN_PATH="$(resolve_bin)"

if [[ "$BACKGROUND" -eq 1 ]]; then
  rm -f "$RT_FILE"
  LOG_FILE="$LOCIRA_HOME_DIR/locira-ui.log"
  nohup "$BIN_PATH" ui --host "$HOST" --port "$PORT" >"$LOG_FILE" 2>&1 &
  NEW_PID=$!
  echo "$NEW_PID" >"$PID_FILE"
  for _ in $(seq 1 40); do
    if [[ -f "$RT_FILE" ]]; then
      break
    fi
    sleep 0.15
  done
  if [[ -f "$RT_FILE" ]]; then
    UI_URL="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("url",""))' "$RT_FILE" 2>/dev/null || true)"
    echo "Locira 3D Living Brain UI running in background -> $UI_URL (PID $NEW_PID, log: $LOG_FILE)"
  else
    echo "Locira UI started (PID $NEW_PID, log: $LOG_FILE)"
  fi
  if [[ "$WITH_LAB" -eq 1 ]]; then
    "$SCRIPT_DIR/start-learning-lab.sh" --background "${LAB_ARGS[@]}"
  fi
  exit 0
fi

if [[ "$WITH_LAB" -eq 1 ]]; then
  "$SCRIPT_DIR/start-learning-lab.sh" --background "${LAB_ARGS[@]}"
fi

exec "$BIN_PATH" ui --host "$HOST" --port "$PORT"
