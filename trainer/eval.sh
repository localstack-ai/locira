#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TOPIC="${1:-food}"
shift $(( $# >= 1 ? 1 : 0 )) || true
exec python3 "$SCRIPT_DIR/eval_pack.py" "$TOPIC" "$@"
