#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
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

resolve_bin() {
  if [[ -n "${LOCIRA_BIN:-}" && -x "${LOCIRA_BIN}" ]]; then
    echo "$LOCIRA_BIN"
  elif [[ -x "$REPO_DIR/target/release/locira" ]]; then
    echo "$REPO_DIR/target/release/locira"
  elif [[ -x "$HOME/.local/bin/locira" ]]; then
    echo "$HOME/.local/bin/locira"
  elif command -v locira >/dev/null 2>&1; then
    command -v locira
  else
    echo ""
  fi
}

BIN_PATH="$(resolve_bin)"
if [[ -z "$BIN_PATH" || ! -x "$BIN_PATH" ]]; then
  echo "Building Locira release binary..."
  (cd "$REPO_DIR" && cargo build --release --bin locira)
  BIN_PATH="$REPO_DIR/target/release/locira"
fi

if [[ "$MODE" == "gui" ]]; then
  exec python3 -u "$SCRIPT_DIR/setup-gui.py" --bin "$BIN_PATH" "${GUI_ARGS[@]}"
fi

echo "=== Locira Full Setup Wizard (CLI) ==="
echo ""
echo "[1/5] Resolved binary: $BIN_PATH ($("$BIN_PATH" --version 2>/dev/null || echo "locira"))"

echo ""
read -r -p "[2/5] Pull & verify local quantized CPU ONNX models (text_embed + reranker)? [Y/n] " ans_onnx
if [[ -z "$ans_onnx" || "$ans_onnx" =~ ^[Yy]$ ]]; then
  "$BIN_PATH" models pull --role text_embed
  "$BIN_PATH" models pull --role reranker
  "$BIN_PATH" models verify
else
  echo "Skipped ONNX model download (you can run 'locira models pull' anytime)."
fi

echo ""
read -r -p "[3/5] Install always-on background autostart & desktop icon for Locira 3D Brain Viewer (:8777..8797)? [Y/n] " ans_auto
if [[ -z "$ans_auto" || "$ans_auto" =~ ^[Yy]$ ]]; then
  LOCIRA_BIN="$BIN_PATH" "$SCRIPT_DIR/install-autostart.sh" --enable
else
  echo "Skipped autostart install."
fi

echo ""
echo "[4/5] Choose which AI coding agents/IDEs should use Locira memory (--auto-init + SessionStart hooks):"
"$SCRIPT_DIR/install-agents.sh" --hooks --bin "$BIN_PATH"

echo ""
read -r -p "[5/5] Start Locira 3D Brain Viewer in background right now? [Y/n] " ans_start
if [[ -z "$ans_start" || "$ans_start" =~ ^[Yy]$ ]]; then
  read -r -p "Also launch the HTML Small-Model Learning Lab dashboard (:8788+)? [y/N] " ans_lab
  if [[ "$ans_lab" =~ ^[Yy]$ ]]; then
    LOCIRA_BIN="$BIN_PATH" "$SCRIPT_DIR/start-locira.sh" --background --with-lab
  else
    LOCIRA_BIN="$BIN_PATH" "$SCRIPT_DIR/start-locira.sh" --background
  fi
fi

echo ""
echo "Setup complete! Open any project folder in your agent — Locira auto-detects .git/Cargo.toml/package.json and isolates per-project memory in <project>/.locira/ while sharing ~/.locira/permanent/."
echo "For Meta Quest 3 VR & Mixed Reality Passthrough over LAN HTTPS, run: ./scripts/start-vr-https.sh"
