#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
BIN_PATH="$REPO_DIR/target/release/locira"

echo "=== Locira Full Setup Wizard ==="
echo ""

if [[ ! -x "$BIN_PATH" ]]; then
  echo "[1/4] Building Locira release binary..."
  (cd "$REPO_DIR" && cargo build --release --bin locira)
else
  echo "[1/4] Found release binary: $BIN_PATH"
fi

echo ""
read -r -p "[2/4] Install always-on background autostart for Locira 3D Brain Viewer (:8777..8797)? [Y/n] " ans_auto
if [[ -z "$ans_auto" || "$ans_auto" =~ ^[Yy]$ ]]; then
  "$SCRIPT_DIR/install-autostart.sh" --enable
else
  echo "Skipped autostart install."
fi

echo ""
echo "[3/4] Choose which AI coding agents/IDEs should use Locira memory (--auto-init per project):"
"$SCRIPT_DIR/install-agents.sh" --bin "$BIN_PATH"

echo ""
read -r -p "[4/4] Start Locira 3D Brain Viewer in background right now? [Y/n] " ans_start
if [[ -z "$ans_start" || "$ans_start" =~ ^[Yy]$ ]]; then
  read -r -p "Also launch the HTML Small-Model Learning Lab dashboard (:8788+)? [y/N] " ans_lab
  if [[ "$ans_lab" =~ ^[Yy]$ ]]; then
    "$SCRIPT_DIR/start-locira.sh" --background --with-lab
  else
    "$SCRIPT_DIR/start-locira.sh" --background
  fi
fi

echo ""
echo "Setup complete! Open any project folder in your agent — Locira auto-detects .git/Cargo.toml/package.json and isolates per-project memory in <project>/.locira/ while sharing ~/.locira/permanent/."
