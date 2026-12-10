#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
LOCIRA_HOME_DIR="${LOCIRA_HOME:-$HOME/.locira}"
HOST="127.0.0.1"
PORT="8788"
MODE="mock-http"
BACKGROUND=0
EXTRA_ARGS=()

while [[ $# -gt 0 ]]; do
  case "$1" in
    --background|-d) BACKGROUND=1; shift ;;
    --host) HOST="$2"; shift 2 ;;
    --port) PORT="$2"; shift 2 ;;
    --mode) MODE="$2"; shift 2 ;;
    --help|-h)
      cat <<'EOF'
Usage: scripts/start-learning-lab.sh [OPTIONS] [-- extra args to eval_small_model_learning.py]
  --background, -d   Run Learning Lab web server in background
  --mode MODE        mock-weak | mock-http | live (default: mock-http)
  --host HOST        Bind host (default: 127.0.0.1)
  --port PORT        Starting port (default: 8788, auto-tries 8788..8808)
EOF
      exit 0
      ;;
    *) EXTRA_ARGS+=("$1"); shift ;;
  esac
done

BIN_PATH="${LOCIRA_BIN:-$REPO_DIR/target/release/locira}"
if [[ ! -x "$BIN_PATH" ]]; then
  (cd "$REPO_DIR" && cargo build --release --bin locira)
fi

CMD=(python3 -u "$REPO_DIR/tests/eval_small_model_learning.py" --serve --host "$HOST" --port "$PORT" --mode "$MODE" --bin "$BIN_PATH")
if [[ ${#EXTRA_ARGS[@]} -gt 0 ]]; then
  CMD+=("${EXTRA_ARGS[@]}")
fi

if [[ "$BACKGROUND" -eq 1 ]]; then
  mkdir -p "$LOCIRA_HOME_DIR"
  LOG_FILE="$LOCIRA_HOME_DIR/learning-lab.log"
  nohup "${CMD[@]}" >"$LOG_FILE" 2>&1 &
  LAB_PID=$!
  echo "$LAB_PID" >"$LOCIRA_HOME_DIR/lab.pid"
  for _ in $(seq 1 30); do
    if grep -q "listening on http://" "$LOG_FILE" 2>/dev/null; then
      break
    fi
    sleep 0.2
  done
  LINE="$(grep -m1 "listening on http://" "$LOG_FILE" 2>/dev/null || true)"
  if [[ -n "$LINE" ]]; then
    echo "$LINE (PID $LAB_PID)"
  else
    echo "Learning Lab started in background (PID $LAB_PID, log: $LOG_FILE)"
  fi
  exit 0
fi

exec "${CMD[@]}"
