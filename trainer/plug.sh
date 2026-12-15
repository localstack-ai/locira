#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TOPIC="${1:-food}"
MODE="${2:-sub-brain}"
shift $(( $# >= 2 ? 2 : $# )) || true
exec python3 "$SCRIPT_DIR/brain_trainer.py" "$TOPIC" --plug-only --plug-mode "$MODE" "$@"
