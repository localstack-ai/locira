#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
BIN_PATH="${LOCIRA_BIN:-$REPO_DIR/target/release/locira}"
MODE="gui"
GUI_ARGS=()

while [[ $# -gt 0 ]]; do
  case "$1" in
    --cli) MODE="cli"; shift ;;
    --gui) MODE="gui"; shift ;;
    --no-open) GUI_ARGS+=("--no-open"); shift ;;
    --host) GUI_ARGS+=("--host" "$2"); shift 2 ;;
    --port) GUI_ARGS+=("--port" "$2"); shift 2 ;;
    --help|-h)
      cat <<'EOF'
Usage: scripts/setup-locira.sh [OPTIONS]
  --gui          Launch interactive Web Setup & Install GUI (default, :8789+)
  --cli          Run terminal text setup wizard instead of Web GUI
  --no-open      Do not auto-open browser in GUI mode
  --host HOST    GUI bind host (default: 127.0.0.1)
  --port PORT    GUI starting port (default: 8789, tries 8789..8809)
EOF
      exit 0
      ;;
    *) GUI_ARGS+=("$1"); shift ;;
  esac
done

if [[ ! -x "$BIN_PATH" ]]; then
  echo "Building Locira release binary..."
  (cd "$REPO_DIR" && cargo build --release --bin locira)
fi

if [[ "$MODE" == "gui" ]]; then
  exec python3 -u "$SCRIPT_DIR/setup-gui.py" --bin "$BIN_PATH" "${GUI_ARGS[@]}"
fi

echo "=== Locira Full Setup Wizard (CLI) ==="
echo ""
echo "[1/4] Found release binary: $BIN_PATH"

echo ""
read -r -p "[2/4] Install always-on background autostart for Locira 3D Brain Viewer (:8777..8797)? [Y/n] " ans_auto
if [[ -z "$ans_auto" || "$ans_auto" =~ ^[Yy]$ ]]; then
  "$SCRIPT_DIR/install-autostart.sh" --enable
else
  echo "Skipped autostart install."
fi

echo ""
echo "[3/4] Choose which AI coding agents/IDEs should use Locira memory (--auto-init + SessionStart hooks):"
"$SCRIPT_DIR/install-agents.sh" --hooks --bin "$BIN_PATH"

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
