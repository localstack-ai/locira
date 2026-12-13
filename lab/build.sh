#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
TRACK="${1:-zig-latest}"
TRACK_DIR="$SCRIPT_DIR/tracks/$TRACK"

if [[ ! -d "$TRACK_DIR" ]]; then
  echo "Error: track '$TRACK' not found under $SCRIPT_DIR/tracks/" >&2
  exit 1
fi

LOCIRA_BIN="${LOCIRA_BIN:-$REPO_DIR/target/release/locira}"
if [[ ! -x "$LOCIRA_BIN" ]]; then
  echo "[lab/build] Building release locira binary..."
  (cd "$REPO_DIR" && cargo build --release --bin locira)
fi

STAGE_DIR="$SCRIPT_DIR/.build-stage"
rm -rf "$STAGE_DIR"
mkdir -p "$STAGE_DIR/plugins/hermes/locira" "$STAGE_DIR/plugins/pi" "$STAGE_DIR/scripts" "$STAGE_DIR/runner"

cleanup() {
  rm -rf "$STAGE_DIR"
}
trap cleanup EXIT

cp "$LOCIRA_BIN" "$STAGE_DIR/locira"
cp "$REPO_DIR/plugins/hermes/locira/__init__.py" "$STAGE_DIR/plugins/hermes/locira/__init__.py"
cp "$REPO_DIR/plugins/pi/locira.ts" "$STAGE_DIR/plugins/pi/locira.ts"
cp "$REPO_DIR/scripts/install-agents.py" "$STAGE_DIR/scripts/install-agents.py"
cp "$SCRIPT_DIR/runner/"*.py "$STAGE_DIR/runner/"

HERMES_SRC="${HERMES_SRC:-$HOME/.hermes/hermes-agent}"
if [[ -d "$HERMES_SRC/.git" ]]; then
  echo "[lab/build] Archiving clean Hermes source from $HERMES_SRC (HEAD)..."
  git -C "$HERMES_SRC" archive --format=tar.gz HEAD -o "$STAGE_DIR/hermes-agent.tar.gz"
else
  echo "[lab/build] Cloning clean Hermes source from GitHub..."
  git clone --depth 1 https://github.com/NousResearch/hermes-agent.git "$STAGE_DIR/hermes-clone"
  git -C "$STAGE_DIR/hermes-clone" archive --format=tar.gz HEAD -o "$STAGE_DIR/hermes-agent.tar.gz"
  rm -rf "$STAGE_DIR/hermes-clone"
fi

echo "[lab/build] Building base image locira-hermes-lab-base:latest..."
docker build \
  -f "$SCRIPT_DIR/Dockerfile.base" \
  -t locira-hermes-lab-base:latest \
  "$STAGE_DIR"

# Stage track build context WITHOUT exam_tasks.json or reference_check.py (held-out on host only)
TRACK_STAGE="$STAGE_DIR/track_ctx"
mkdir -p "$TRACK_STAGE"
cp "$TRACK_DIR/Dockerfile.track" "$TRACK_STAGE/Dockerfile.track"
cp "$TRACK_DIR/track.json" "$TRACK_STAGE/track.json"
cp "$TRACK_DIR/seeds.json" "$TRACK_STAGE/seeds.json"
cp "$TRACK_DIR/practice_tasks.json" "$TRACK_STAGE/practice_tasks.json"
cp "$TRACK_DIR/verify.py" "$TRACK_STAGE/verify.py"

IMAGE_TAG="locira-hermes-lab-${TRACK}:latest"
echo "[lab/build] Building track image ${IMAGE_TAG}..."
docker build \
  -f "$TRACK_STAGE/Dockerfile.track" \
  -t "$IMAGE_TAG" \
  "$TRACK_STAGE"

echo "[lab/build] Verifying installed versions inside ${IMAGE_TAG}..."
docker run --rm "$IMAGE_TAG" sh -c '
  set -e
  echo "hermes: $(hermes --version 2>&1 | head -n1)"
  echo "pi: $(pi --version 2>&1 | head -n1)"
  echo "locira: $(locira --version)"
  cat /opt/track/track.json
'
