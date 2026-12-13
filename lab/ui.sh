#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PORT="${1:-8790}"
if [[ $# -gt 0 ]]; then
  shift
fi

exec python3 -u "$SCRIPT_DIR/arena_ui.py" --port "$PORT" "$@"
