#!/usr/bin/env bash
set -euo pipefail

# Native HTTPS/WSS wrapper for Meta Quest 3 WebXR (`locira ui --tls`).

HTTPS_PORT="8778"
BACKEND_PORT="8777"
LOCIRA_BIN="${LOCIRA_BIN:-$(command -v locira || echo "$HOME/.local/bin/locira")}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --port) HTTPS_PORT="$2"; shift 2 ;;
    --backend-port) BACKEND_PORT="$2"; shift 2 ;;
    -h|--help)
      cat <<'EOF'
Usage: scripts/start-vr-https.sh [OPTIONS]
  Starts Locira with native LAN TLS (`locira ui --tls --lan --tls-port <PORT>`).
EOF
      exit 0
      ;;
    *) echo "Unknown flag: $1" >&2; exit 2 ;;
  esac
done

exec "$LOCIRA_BIN" ui --host 127.0.0.1 --port "$BACKEND_PORT" --lan --tls --tls-port "$HTTPS_PORT"
