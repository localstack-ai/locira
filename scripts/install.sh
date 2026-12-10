#!/usr/bin/env bash
set -euo pipefail

# Locira portable installer: downloads a prebuilt GitHub Release tarball (when tagged)
# or compiles from source via Cargo, installs to ~/.local/bin/locira, and optionally
# pulls local quantized ONNX models (--with-onnx).

REPO="${LOCIRA_REPO:-localstack-ai/locira}"
INSTALL_DIR="${LOCIRA_INSTALL_DIR:-$HOME/.local/bin}"
WITH_ONNX=0

for arg in "$@"; do
  case "$arg" in
    --with-onnx) WITH_ONNX=1 ;;
    -h|--help)
      echo "Usage: $0 [--with-onnx]"
      echo "  --with-onnx   Pull quantized CPU ONNX embedder + reranker into ~/.locira/models"
      exit 0
      ;;
  esac
done

mkdir -p "$INSTALL_DIR"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
ARCH="$(uname -m)"
TARGET=""
if [ "$OS" = "linux" ] && [ "$ARCH" = "x86_64" ]; then
  TARGET="linux-x86_64"
elif [ "$OS" = "darwin" ] && [ "$ARCH" = "arm64" ]; then
  TARGET="macos-arm64"
fi

INSTALLED=0
if [ -n "$TARGET" ] && command -v curl >/dev/null 2>&1; then
  TMP_DIR="$(mktemp -d)"
  trap 'rm -rf "$TMP_DIR"' EXIT
  REL_URL="https://github.com/$REPO/releases/latest/download/locira-${TARGET}.tar.gz"
  if curl -fsSL "$REL_URL" -o "$TMP_DIR/locira.tar.gz" 2>/dev/null; then
    tar -xzf "$TMP_DIR/locira.tar.gz" -C "$TMP_DIR"
    install -m 755 "$TMP_DIR/locira" "$INSTALL_DIR/locira"
    INSTALLED=1
    echo "Installed prebuilt locira ($TARGET) -> $INSTALL_DIR/locira"
  fi
fi

if [ "$INSTALLED" -eq 0 ]; then
  if [ -f "$REPO_ROOT/Cargo.toml" ] && command -v cargo >/dev/null 2>&1; then
    echo "Building locira from local source..."
    (cd "$REPO_ROOT" && cargo build --release --bin locira)
    install -m 755 "$REPO_ROOT/target/release/locira" "$INSTALL_DIR/locira"
    echo "Installed locira -> $INSTALL_DIR/locira"
  else
    echo "Error: Could not fetch prebuilt release and local Cargo build environment was not found." >&2
    exit 1
  fi
fi

if [ "$WITH_ONNX" -eq 1 ]; then
  "$INSTALL_DIR/locira" models pull --role text_embed
  "$INSTALL_DIR/locira" models pull --role reranker
  "$INSTALL_DIR/locira" models verify
fi

if [[ ":$PATH:" != *":$INSTALL_DIR:"* ]]; then
  echo "Note: Add $INSTALL_DIR to your PATH (e.g. export PATH=\"$INSTALL_DIR:\$PATH\")."
fi
