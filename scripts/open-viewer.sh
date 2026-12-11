#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LOCIRA_HOME_DIR="${LOCIRA_HOME:-$HOME/.locira}"
RT_FILE="$LOCIRA_HOME_DIR/ui-runtime.json"
NO_OPEN=0
START_ARGS=()

while [[ $# -gt 0 ]]; do
  case "$1" in
    --no-open) NO_OPEN=1; shift ;;
    --host|--port)
      if [[ $# -lt 2 ]]; then
        echo "Missing value for $1" >&2
        exit 2
      fi
      START_ARGS+=("$1" "$2")
      shift 2
      ;;
    -h|--help)
      cat <<'EOF'
Usage: scripts/open-viewer.sh [OPTIONS]
  Starts Locira 3D Living Brain UI in the background if not already running,
  reuses any live instance from $LOCIRA_HOME/ui-runtime.json, prints the URL,
  and opens it in your default browser.

Options:
  --no-open      Start/reuse the viewer and print the URL without opening a browser
  --host HOST    Forwarded to scripts/start-locira.sh when starting
  --port PORT    Forwarded to scripts/start-locira.sh when starting
  -h, --help     Show this help message
EOF
      exit 0
      ;;
    *) echo "Unknown flag: $1" >&2; exit 2 ;;
  esac
done

read_live_url() {
  python3 - "$RT_FILE" <<'PY' 2>/dev/null || true
import json, os, sys
from pathlib import Path

rt_path = Path(sys.argv[1])
if not rt_path.is_file():
    sys.exit(1)
rt = json.loads(rt_path.read_text(encoding="utf-8"))
pid = int(rt.get("pid") or 0)
url = str(rt.get("url") or "").strip()
if pid > 0 and url:
    os.kill(pid, 0)
    print(f"{pid}\t{url}")
    sys.exit(0)
sys.exit(1)
PY
}

LIVE_INFO="$(read_live_url)"
UI_URL=""
UI_PID=""

if [[ -n "$LIVE_INFO" ]]; then
  UI_PID="${LIVE_INFO%%$'\t'*}"
  UI_URL="${LIVE_INFO#*$'\t'}"
  echo "Locira 3D Viewer already running -> $UI_URL (PID $UI_PID)"
else
  "$SCRIPT_DIR/start-locira.sh" --background "${START_ARGS[@]}" >/dev/null
  LIVE_INFO="$(read_live_url)"
  if [[ -n "$LIVE_INFO" ]]; then
    UI_PID="${LIVE_INFO%%$'\t'*}"
    UI_URL="${LIVE_INFO#*$'\t'}"
    echo "Locira 3D Viewer started -> $UI_URL (PID $UI_PID)"
  else
    UI_URL="http://127.0.0.1:8777"
    echo "Locira 3D Viewer started -> $UI_URL"
  fi
fi

if [[ "$NO_OPEN" -eq 0 ]]; then
  if command -v xdg-open >/dev/null 2>&1; then
    nohup xdg-open "$UI_URL" >/dev/null 2>&1 &
  elif command -v open >/dev/null 2>&1; then
    nohup open "$UI_URL" >/dev/null 2>&1 &
  elif command -v wslview >/dev/null 2>&1; then
    nohup wslview "$UI_URL" >/dev/null 2>&1 &
  else
    echo "Open in browser: $UI_URL"
  fi
fi
