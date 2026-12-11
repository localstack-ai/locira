#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LOCIRA_HOME_DIR="${LOCIRA_HOME:-$HOME/.locira}"
HTTPS_PORT="8778"
BACKEND_PORT="8777"
ACTION="start"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --port) HTTPS_PORT="$2"; shift 2 ;;
    --backend-port) BACKEND_PORT="$2"; shift 2 ;;
    --stop) ACTION="stop"; shift ;;
    --status) ACTION="status"; shift ;;
    -h|--help)
      cat <<'EOF'
Usage: scripts/start-vr-https.sh [OPTIONS]
  Exposes the Locira 3D Living Brain Viewer over local LAN HTTPS (via caddy + openssl)
  so Meta Quest Browser enables WebXR (Enter VR & Enter MR Passthrough).

Options:
  --port PORT           HTTPS listen port (default: 8778)
  --backend-port PORT   Local Locira UI port (default: 8777)
  --status              Show running HTTPS proxy status
  --stop                Stop the LAN HTTPS proxy
  -h, --help            Show this help message
EOF
      exit 0
      ;;
    *) echo "Unknown flag: $1" >&2; exit 2 ;;
  esac
done

mkdir -p "$LOCIRA_HOME_DIR"
PID_FILE="$LOCIRA_HOME_DIR/vr-https.pid"
LOG_FILE="$LOCIRA_HOME_DIR/vr-https.log"
CERT_FILE="$LOCIRA_HOME_DIR/vr-cert.pem"
KEY_FILE="$LOCIRA_HOME_DIR/vr-key.pem"
IP_FILE="$LOCIRA_HOME_DIR/vr-ip.txt"
CADDY_FILE="$LOCIRA_HOME_DIR/vr-caddyfile"

detect_lan_ip() {
  local ip=""
  ip="$(ip route get 1.1.1.1 2>/dev/null | awk '{for(i=1;i<=NF;i++) if($i=="src") {print $(i+1); exit}}' || true)"
  if [[ -z "$ip" ]]; then
    ip="$(hostname -I 2>/dev/null | tr ' ' '\n' | grep -E '^(192\.168\.|10\.|172\.(1[6-9]|2[0-9]|3[0-1])\.)' | head -n 1 || true)"
  fi
  echo "${ip:-127.0.0.1}"
}

if [[ "$ACTION" == "status" ]]; then
  LAN_IP="$(detect_lan_ip)"
  if [[ -f "$PID_FILE" ]] && kill -0 "$(cat "$PID_FILE" 2>/dev/null || echo 0)" 2>/dev/null; then
    echo "Locira VR HTTPS: RUNNING (PID $(cat "$PID_FILE")) -> https://${LAN_IP}:${HTTPS_PORT}"
  else
    echo "Locira VR HTTPS: STOPPED"
  fi
  exit 0
fi

if [[ "$ACTION" == "stop" ]]; then
  if [[ -f "$PID_FILE" ]]; then
    PID="$(cat "$PID_FILE" 2>/dev/null || true)"
    if [[ -n "$PID" ]] && kill -0 "$PID" 2>/dev/null; then
      kill "$PID" 2>/dev/null || true
      echo "Stopped Locira VR HTTPS proxy (PID $PID)"
    fi
    rm -f "$PID_FILE"
  fi
  exit 0
fi

for cmd in caddy openssl; do
  if ! command -v "$cmd" >/dev/null 2>&1; then
    echo "Error: '$cmd' is required for scripts/start-vr-https.sh" >&2
    exit 1
  fi
done

LAN_IP="$(detect_lan_ip)"

# Ensure Locira backend UI is running on 0.0.0.0:<BACKEND_PORT>
RT_FILE="$LOCIRA_HOME_DIR/ui-runtime.json"
BACKEND_ALIVE=0
if [[ -f "$RT_FILE" ]]; then
  B_PID="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("pid",0))' "$RT_FILE" 2>/dev/null || echo 0)"
  if [[ "$B_PID" -gt 0 ]] && kill -0 "$B_PID" 2>/dev/null; then
    BACKEND_ALIVE=1
    BACKEND_PORT="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("port",8777))' "$RT_FILE" 2>/dev/null || echo "$BACKEND_PORT")"
  fi
fi
if [[ "$BACKEND_ALIVE" -eq 0 ]]; then
  "$SCRIPT_DIR/start-locira.sh" --background --host 0.0.0.0 --port "$BACKEND_PORT"
  if [[ -f "$RT_FILE" ]]; then
    BACKEND_PORT="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("port",8777))' "$RT_FILE" 2>/dev/null || echo "$BACKEND_PORT")"
  fi
fi

# Stop any stale proxy first
if [[ -f "$PID_FILE" ]]; then
  OLD_PID="$(cat "$PID_FILE" 2>/dev/null || true)"
  if [[ -n "$OLD_PID" ]] && kill -0 "$OLD_PID" 2>/dev/null; then
    kill "$OLD_PID" 2>/dev/null || true
    sleep 0.2
  fi
  rm -f "$PID_FILE"
fi

PREV_IP="$(cat "$IP_FILE" 2>/dev/null || true)"
if [[ ! -f "$CERT_FILE" || ! -f "$KEY_FILE" || "$PREV_IP" != "$LAN_IP" ]]; then
  openssl req -x509 -newkey rsa:2048 -nodes \
    -keyout "$KEY_FILE" -out "$CERT_FILE" -days 365 \
    -subj "/CN=$LAN_IP" \
    -addext "subjectAltName=IP:${LAN_IP},IP:127.0.0.1,DNS:localhost" \
    >/dev/null 2>&1
  echo "$LAN_IP" >"$IP_FILE"
fi

cat >"$CADDY_FILE" <<EOF
{
  admin off
  auto_https off
}
https://:${HTTPS_PORT} {
  tls ${CERT_FILE} ${KEY_FILE}
  reverse_proxy 127.0.0.1:${BACKEND_PORT}
}
EOF

nohup caddy run --config "$CADDY_FILE" --adapter caddyfile >"$LOG_FILE" 2>&1 &
NEW_PID=$!
echo "$NEW_PID" >"$PID_FILE"

for _ in $(seq 1 25); do
  if ! kill -0 "$NEW_PID" 2>/dev/null; then
    echo "Error: caddy exited early (see $LOG_FILE)" >&2
    cat "$LOG_FILE" >&2 || true
    exit 1
  fi
  if curl -sk "https://127.0.0.1:${HTTPS_PORT}/v1/viewer/stats" >/dev/null 2>&1; then
    break
  fi
  sleep 0.15
done

echo "Locira Quest 3 HTTPS Viewer -> https://${LAN_IP}:${HTTPS_PORT} (PID ${NEW_PID} -> 127.0.0.1:${BACKEND_PORT})"
echo "On Quest 3 Browser: tap 'Advanced -> Proceed' once on the local cert prompt, then click 'Enter VR' or 'Enter MR'."
