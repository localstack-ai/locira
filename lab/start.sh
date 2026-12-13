#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TRACK="${1:-zig-latest}"
if [[ $# -gt 0 ]]; then
  shift
fi

IMAGE_TAG="locira-hermes-lab-${TRACK}:latest"
if ! docker image inspect "$IMAGE_TAG" >/dev/null 2>&1; then
  echo "[lab/start] Building missing image $IMAGE_TAG..."
  "$SCRIPT_DIR/build.sh" "$TRACK"
fi

echo "[lab/start] Launching side-by-side Hermes + Locira lab (track=$TRACK)..."
exec python3 -u "$SCRIPT_DIR/orchestrator.py" --track "$TRACK" "$@"
