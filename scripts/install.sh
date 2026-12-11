#!/usr/bin/env bash
set -euo pipefail

# Locira portable installer: downloads a prebuilt GitHub Release tarball (when tagged)
# or compiles from source via Cargo, atomically installs to ~/.local/bin/locira,
# installs the desktop app icon (when run from a repo checkout), and optionally
# pulls local quantized CPU ONNX models (--with-onnx).

REPO="${LOCIRA_REPO:-localstack-ai/locira}"
INSTALL_DIR="${LOCIRA_INSTALL_DIR:-$HOME/.local/bin}"
WITH_ONNX=1
FROM_SOURCE=0
WITH_AUTOSTART=0
WITH_SETUP=0

usage() {
  cat <<'EOF'
Usage: install.sh [OPTIONS]
  --with-onnx         Pull quantized CPU ONNX embedder + reranker into ~/.locira/models (default)
  --no-onnx           Skip automatic ONNX model download (lexical FTS5 + int8 mode only)
  --from-source       Skip prebuilt release lookup and build from local Cargo source
  --with-autostart    Enable always-on background autostart after install (repo checkout)
  --with-setup        Launch interactive Setup GUI/Wizard after install (repo checkout)
  --install-dir DIR   Override binary install directory (default: ~/.local/bin)
  -h, --help          Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --with-onnx) WITH_ONNX=1; shift ;;
    --no-onnx) WITH_ONNX=0; shift ;;
    --from-source) FROM_SOURCE=1; shift ;;
    --with-autostart) WITH_AUTOSTART=1; shift ;;
    --with-setup) WITH_SETUP=1; shift ;;
    --install-dir)
      if [[ $# -lt 2 || -z "${2:-}" ]]; then
        echo "Error: --install-dir requires a directory path" >&2
        exit 2
      fi
      INSTALL_DIR="$2"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

SCRIPT_SOURCE="${BASH_SOURCE[0]:-}"
SCRIPT_DIR=""
REPO_ROOT=""
if [[ -n "$SCRIPT_SOURCE" && -f "$SCRIPT_SOURCE" ]]; then
  SCRIPT_DIR="$(cd "$(dirname "$SCRIPT_SOURCE")" && pwd)"
  REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
fi

mkdir -p "$INSTALL_DIR"

install_binary_atomic() {
  local src="$1"
  local dst="$2"
  local tmp="${dst}.tmp.$$"
  install -m 755 "$src" "$tmp"
  mv -f "$tmp" "$dst"
}

OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
ARCH="$(uname -m)"
TARGET=""
if [[ "$OS" == "linux" && "$ARCH" == "x86_64" ]]; then
  TARGET="linux-x86_64"
elif [[ "$OS" == "darwin" && "$ARCH" == "arm64" ]]; then
  TARGET="macos-arm64"
fi

INSTALLED=0
if [[ "$FROM_SOURCE" -eq 0 && -n "$TARGET" ]] && command -v curl >/dev/null 2>&1; then
  TMP_DIR="$(mktemp -d)"
  trap 'rm -rf "$TMP_DIR"' EXIT
  REL_URL="https://github.com/$REPO/releases/latest/download/locira-${TARGET}.tar.gz"
  if curl -fsSL "$REL_URL" -o "$TMP_DIR/locira.tar.gz" 2>/dev/null; then
    tar -xzf "$TMP_DIR/locira.tar.gz" -C "$TMP_DIR"
    if [[ -f "$TMP_DIR/locira" ]]; then
      install_binary_atomic "$TMP_DIR/locira" "$INSTALL_DIR/locira"
      INSTALLED=1
      echo "Installed prebuilt locira ($TARGET) -> $INSTALL_DIR/locira"
    fi
  fi
fi

if [[ "$INSTALLED" -eq 0 ]]; then
  if [[ -n "$REPO_ROOT" && -f "$REPO_ROOT/Cargo.toml" ]] && command -v cargo >/dev/null 2>&1; then
    echo "Building locira from local source..."
    (cd "$REPO_ROOT" && cargo build --release --bin locira)
    install_binary_atomic "$REPO_ROOT/target/release/locira" "$INSTALL_DIR/locira"
    echo "Installed locira (source build) -> $INSTALL_DIR/locira"
  else
    echo "Error: Could not fetch prebuilt release and local Cargo build environment was not found." >&2
    exit 1
  fi
fi

if [[ -n "$REPO_ROOT" && -f "$REPO_ROOT/docs/assets/locira-icon.png" ]]; then
  ICON_DIR="$HOME/.local/share/icons/hicolor/256x256/apps"
  mkdir -p "$ICON_DIR"
  cp "$REPO_ROOT/docs/assets/locira-icon.png" "$ICON_DIR/locira.png"
fi

if [[ "$WITH_ONNX" -eq 1 ]]; then
  echo "Pulling default local CPU ONNX SOTA models (use --no-onnx to skip)..."
  if "$INSTALL_DIR/locira" models pull --role text_embed \
    && "$INSTALL_DIR/locira" models pull --role reranker \
    && "$INSTALL_DIR/locira" models verify; then
    echo "ONNX SOTA models ready (bge-small-en-v1.5-int8 + ms-marco-MiniLM-L-6-v2-int8)."
  else
    echo "Warning: ONNX model download failed (offline?). Falling back cleanly to lexical FTS5 + int8 until you run 'locira models pull'." >&2
  fi
fi

INSTALLED_VER="$("$INSTALL_DIR/locira" --version 2>/dev/null || echo "locira")"
echo ""
echo "Installed: $INSTALLED_VER -> $INSTALL_DIR/locira"

MISSING_VR=()
command -v caddy >/dev/null 2>&1 || MISSING_VR+=("caddy")
command -v openssl >/dev/null 2>&1 || MISSING_VR+=("openssl")
if [[ ${#MISSING_VR[@]} -eq 0 ]]; then
  echo "Quest 3 VR/MR HTTPS: ready (./scripts/start-vr-https.sh)"
else
  echo "Quest 3 VR/MR HTTPS: optional dependencies not found (${MISSING_VR[*]})"
fi

if [[ -n "$SCRIPT_DIR" ]]; then
  echo ""
  echo "Next steps:"
  echo "  ./scripts/open-viewer.sh      # Launch 3D Living Brain UI in browser"
  echo "  ./scripts/start-vr-https.sh   # Meta Quest 3 VR & Mixed Reality LAN HTTPS (:8778)"
  echo "  ./scripts/setup-locira.sh     # Configure MCP across agents, sleep LLM & attention"
  echo "  ./scripts/install-autostart.sh --enable  # Enable user-level login autostart"
fi

if [[ ":$PATH:" != *":$INSTALL_DIR:"* ]]; then
  echo ""
  echo "Note: Add $INSTALL_DIR to your PATH (e.g. export PATH=\"$INSTALL_DIR:\$PATH\")."
fi

if [[ "$WITH_AUTOSTART" -eq 1 ]]; then
  if [[ -n "$SCRIPT_DIR" && -x "$SCRIPT_DIR/install-autostart.sh" ]]; then
    LOCIRA_BIN="$INSTALL_DIR/locira" "$SCRIPT_DIR/install-autostart.sh" --enable
  else
    echo "Warning: --with-autostart requires running from a local repository checkout." >&2
  fi
fi

if [[ "$WITH_SETUP" -eq 1 ]]; then
  if [[ -n "$SCRIPT_DIR" && -x "$SCRIPT_DIR/setup-locira.sh" ]]; then
    exec env LOCIRA_BIN="$INSTALL_DIR/locira" "$SCRIPT_DIR/setup-locira.sh"
  else
    echo "Warning: --with-setup requires running from a local repository checkout." >&2
  fi
fi
