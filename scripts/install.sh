#!/usr/bin/env bash
set -euo pipefail

# Locira portable installer with SHA256SUMS verification, local ONNX model pull,
# and hand-off to `locira setup` over /dev/tty.

REPO="${LOCIRA_REPO:-localstack-ai/locira}"
INSTALL_DIR="${LOCIRA_INSTALL_DIR:-$HOME/.local/bin}"
WITH_ONNX=1
FROM_SOURCE=0
WITH_AUTOSTART=0
WITH_SETUP=1
SKIP_VERIFY="${LOCIRA_SKIP_VERIFY:-0}"

usage() {
  cat <<'EOF'
Usage: install.sh [OPTIONS]
  --with-onnx         Pull quantized CPU ONNX embedder + reranker into ~/.locira/models (default)
  --no-onnx           Skip automatic ONNX model download
  --from-source       Skip prebuilt release lookup and build from local Cargo source
  --with-autostart    Enable always-on background user daemon service
  --no-setup          Skip handing off to `locira setup` after binary install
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
    --no-setup) WITH_SETUP=0; shift ;;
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
TMP_DIR=""
cleanup() {
  if [[ -n "$TMP_DIR" && -d "$TMP_DIR" ]]; then
    rm -rf "$TMP_DIR"
  fi
}
trap cleanup EXIT

install_binary_atomic() {
  local src="$1"
  local dst="$2"
  local tmp="${dst}.tmp.$$"
  install -m 755 "$src" "$tmp"
  mv -f "$tmp" "$dst"
}

verify_sha256() {
  local file="$1"
  local sums_file="$2"
  local artifact="$3"
  local expected
  expected="$(grep -E "[[:space:]](\./)?${artifact}$" "$sums_file" | head -n 1 | awk '{print $1}' || true)"
  if [[ -z "$expected" ]]; then
    echo "Error: checksum entry for ${artifact} missing in SHA256SUMS" >&2
    return 1
  fi
  local actual=""
  if command -v sha256sum >/dev/null 2>&1; then
    actual="$(sha256sum "$file" | awk '{print $1}')"
  elif command -v shasum >/dev/null 2>&1; then
    actual="$(shasum -a 256 "$file" | awk '{print $1}')"
  else
    echo "Error: neither sha256sum nor shasum found to verify download" >&2
    return 1
  fi
  if [[ "$actual" != "$expected" ]]; then
    echo "Error: SHA-256 mismatch for ${artifact} (expected ${expected}, got ${actual})" >&2
    return 1
  fi
  echo "Verified SHA-256 for ${artifact} (${actual:0:12}...)"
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
  ARTIFACT="locira-${TARGET}.tar.gz"
  REL_BASE="https://github.com/$REPO/releases/latest/download"
  if curl -fsSL "${REL_BASE}/${ARTIFACT}" -o "$TMP_DIR/${ARTIFACT}" 2>/dev/null; then
    if [[ "$SKIP_VERIFY" != "1" ]]; then
      if curl -fsSL "${REL_BASE}/SHA256SUMS" -o "$TMP_DIR/SHA256SUMS" 2>/dev/null; then
        verify_sha256 "$TMP_DIR/${ARTIFACT}" "$TMP_DIR/SHA256SUMS" "$ARTIFACT"
      else
        echo "Warning: SHA256SUMS unavailable; falling back to source build if available." >&2
        rm -f "$TMP_DIR/${ARTIFACT}"
      fi
    fi
    if [[ -f "$TMP_DIR/${ARTIFACT}" ]]; then
      tar -xzf "$TMP_DIR/${ARTIFACT}" -C "$TMP_DIR"
      if [[ -f "$TMP_DIR/locira" ]]; then
        install_binary_atomic "$TMP_DIR/locira" "$INSTALL_DIR/locira"
        INSTALLED=1
        echo "Installed verified prebuilt locira ($TARGET) -> $INSTALL_DIR/locira"
      fi
    fi
  fi
fi

if [[ "$INSTALLED" -eq 0 ]]; then
  if [[ -n "$REPO_ROOT" && -f "$REPO_ROOT/Cargo.toml" ]] && command -v cargo >/dev/null 2>&1; then
    echo "Building locira from local source..."
    (cd "$REPO_ROOT" && cargo build --release --bin locira)
    install_binary_atomic "$REPO_ROOT/target/release/locira" "$INSTALL_DIR/locira"
    INSTALLED=1
    echo "Installed locira (source build) -> $INSTALL_DIR/locira"
  else
    echo "Error: Could not verify prebuilt release and no local Cargo source tree was found." >&2
    exit 1
  fi
fi

if [[ "$WITH_ONNX" -eq 1 ]]; then
  echo "Pulling default local CPU ONNX SOTA models (use --no-onnx to skip)..."
  if "$INSTALL_DIR/locira" models pull --role text_embed \
    && "$INSTALL_DIR/locira" models pull --role reranker \
    && "$INSTALL_DIR/locira" models verify; then
    echo "ONNX SOTA models ready."
  else
    echo "Warning: ONNX model download failed; run 'locira models pull' when online." >&2
  fi
fi

if [[ "$WITH_AUTOSTART" -eq 1 ]]; then
  "$INSTALL_DIR/locira" service install
fi

if [[ "$WITH_SETUP" -eq 1 ]]; then
  if [[ -r /dev/tty && -w /dev/tty ]]; then
    "$INSTALL_DIR/locira" setup < /dev/tty
  else
    "$INSTALL_DIR/locira" setup --non-interactive --no-service --no-browser
  fi
fi

echo ""
echo "Installed: $("$INSTALL_DIR/locira" --version 2>/dev/null || echo locira) -> $INSTALL_DIR/locira"
echo "Run 'locira ui' (or 'locira ui --tls' for Quest 3 WebXR) to launch the 3D Living Brain."
