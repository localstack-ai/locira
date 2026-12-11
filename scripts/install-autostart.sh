#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
LOCAL_BIN_DIR="$HOME/.local/bin"
SYSTEMD_USER_DIR="$HOME/.config/systemd/user"
AUTOSTART_DIR="$HOME/.config/autostart"
APPS_DIR="$HOME/.local/share/applications"
ICON_SRC="$REPO_DIR/docs/assets/locira-icon.png"
ICON_DIR="$HOME/.local/share/icons/hicolor/256x256/apps"
ICON_DST="$ICON_DIR/locira.png"
SERVICE_FILE="$SYSTEMD_USER_DIR/locira-ui.service"
DESKTOP_FILE="$AUTOSTART_DIR/locira-ui.desktop"
APP_DESKTOP_FILE="$APPS_DIR/locira-viewer.desktop"

HOST="127.0.0.1"
ENABLE_NOW=1
NO_SYMLINK=0
DRY_RUN=0
UNINSTALL=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --enable) ENABLE_NOW=1; shift ;;
    --no-systemctl) ENABLE_NOW=0; shift ;;
    --no-symlink) NO_SYMLINK=1; shift ;;
    --dry-run) DRY_RUN=1; shift ;;
    --uninstall|--disable) UNINSTALL=1; shift ;;
    --host)
      if [[ $# -lt 2 || -z "${2:-}" ]]; then
        echo "Error: --host requires an address (e.g. 127.0.0.1 or 0.0.0.0)" >&2
        exit 2
      fi
      HOST="$2"
      shift 2
      ;;
    --help|-h)
      cat <<'EOF'
Usage: scripts/install-autostart.sh [OPTIONS]
  Installs user-level autostart and a desktop app launcher for the Locira 3D Living Brain Viewer (no sudo required).
  Tries ports 8777..8797 automatically so it always finds a free port on boot.

  --enable         Write unit/desktop files AND enable/start systemd user service (default)
  --no-systemctl   Write files only without calling systemctl --user
  --no-symlink     Skip creating ~/.local/bin/locira symlink
  --host HOST      Bind host for UI service (default: 127.0.0.1; use 0.0.0.0 for LAN/Quest access)
  --dry-run        Print actions without writing files
  --uninstall      Disable/stop service and remove user autostart & desktop launcher files
  --disable        Alias for --uninstall
EOF
      exit 0
      ;;
    *) echo "Unknown flag: $1" >&2; exit 2 ;;
  esac
done

if [[ "$UNINSTALL" -eq 1 ]]; then
  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "[dry-run] Would disable locira-ui.service and remove $SERVICE_FILE, $DESKTOP_FILE, and $APP_DESKTOP_FILE"
    exit 0
  fi
  if [[ "$ENABLE_NOW" -eq 1 ]] && command -v systemctl >/dev/null 2>&1; then
    systemctl --user disable --now locira-ui.service 2>/dev/null || true
    systemctl --user daemon-reload 2>/dev/null || true
  fi
  rm -f "$SERVICE_FILE" "$DESKTOP_FILE" "$APP_DESKTOP_FILE" "$ICON_DST"
  echo "Removed Locira UI autostart ($SERVICE_FILE, $DESKTOP_FILE, $APP_DESKTOP_FILE, and $ICON_DST)."
  exit 0
fi

resolve_bin() {
  if [[ -n "${LOCIRA_BIN:-}" && -x "${LOCIRA_BIN}" ]]; then
    echo "$LOCIRA_BIN"
  elif [[ -x "$REPO_DIR/target/release/locira" ]]; then
    echo "$REPO_DIR/target/release/locira"
  elif [[ -x "$LOCAL_BIN_DIR/locira" ]]; then
    echo "$LOCAL_BIN_DIR/locira"
  elif command -v locira >/dev/null 2>&1; then
    command -v locira
  else
    echo "$REPO_DIR/target/release/locira"
  fi
}

BIN_PATH="$(resolve_bin)"
if [[ ! -x "$BIN_PATH" ]]; then
  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "[dry-run] Would build $BIN_PATH via cargo build --release --bin locira"
  else
    (cd "$REPO_DIR" && cargo build --release --bin locira)
  fi
fi

VIEWER_EXEC="\"$BIN_PATH\" ui"
if [[ -x "$REPO_DIR/scripts/open-viewer.sh" ]]; then
  VIEWER_EXEC="\"$REPO_DIR/scripts/open-viewer.sh\""
fi

SERVICE_CONTENT="[Unit]
Description=Locira 3D Living Brain & Cognitive Memory Viewer
After=network.target

[Service]
Type=simple
ExecStart=\"$BIN_PATH\" ui --host $HOST --port 8777
Restart=on-failure
RestartSec=3

[Install]
WantedBy=default.target
"

DESKTOP_CONTENT="[Desktop Entry]
Type=Application
Name=Locira Brain Viewer
Comment=Always-on Locira 3D Living Brain Visualizer & API
Exec=\"$BIN_PATH\" ui --host $HOST --port 8777
Icon=$ICON_DST
Terminal=false
Categories=Development;Utility;
X-GNOME-Autostart-enabled=true
"

APP_DESKTOP_CONTENT="[Desktop Entry]
Type=Application
Name=Locira 3D Brain Viewer
Comment=Open the Locira 3D Living Brain Visualizer
Exec=$VIEWER_EXEC
Icon=$ICON_DST
Terminal=false
Categories=Development;Utility;
"

canonical_path() {
  if command -v readlink >/dev/null 2>&1; then
    readlink -f "$1" 2>/dev/null || echo "$1"
  else
    echo "$1"
  fi
}

BIN_CANON="$(canonical_path "$BIN_PATH")"
LOCAL_BIN_TARGET="$LOCAL_BIN_DIR/locira"
LOCAL_CANON="$(canonical_path "$LOCAL_BIN_TARGET")"

if [[ "$DRY_RUN" -eq 1 ]]; then
  if [[ "$NO_SYMLINK" -eq 0 ]]; then
    if [[ "$BIN_CANON" != "$LOCAL_CANON" && "$BIN_PATH" != "$LOCAL_BIN_TARGET" ]]; then
      echo "[dry-run] Would symlink $LOCAL_BIN_TARGET -> $BIN_PATH"
    else
      echo "[dry-run] Skipping symlink ($LOCAL_BIN_TARGET already resolves to $BIN_PATH)"
    fi
  fi
  echo "[dry-run] Would write $SERVICE_FILE:"
  echo "$SERVICE_CONTENT"
  echo "[dry-run] Would write $DESKTOP_FILE:"
  echo "$DESKTOP_CONTENT"
  echo "[dry-run] Would write $APP_DESKTOP_FILE:"
  echo "$APP_DESKTOP_CONTENT"
  exit 0
fi

if [[ "$NO_SYMLINK" -eq 0 ]]; then
  if [[ "$BIN_CANON" != "$LOCAL_CANON" && "$BIN_PATH" != "$LOCAL_BIN_TARGET" ]]; then
    mkdir -p "$LOCAL_BIN_DIR"
    ln -sf "$BIN_PATH" "$LOCAL_BIN_TARGET"
    echo "Linked $LOCAL_BIN_TARGET -> $BIN_PATH"
  fi
fi

mkdir -p "$SYSTEMD_USER_DIR" "$AUTOSTART_DIR" "$APPS_DIR"
if [[ -f "$ICON_SRC" ]]; then
  mkdir -p "$ICON_DIR"
  cp "$ICON_SRC" "$ICON_DST"
  echo "Installed desktop icon    -> $ICON_DST"
fi
printf '%s' "$SERVICE_CONTENT" >"$SERVICE_FILE"
printf '%s' "$DESKTOP_CONTENT" >"$DESKTOP_FILE"
printf '%s' "$APP_DESKTOP_CONTENT" >"$APP_DESKTOP_FILE"
echo "Wrote systemd user service -> $SERVICE_FILE"
echo "Wrote XDG autostart entry  -> $DESKTOP_FILE"
echo "Wrote desktop app launcher -> $APP_DESKTOP_FILE"

if [[ "$ENABLE_NOW" -eq 1 ]]; then
  if command -v systemctl >/dev/null 2>&1; then
    if systemctl --user daemon-reload && systemctl --user enable --now locira-ui.service; then
      echo "Enabled and started locira-ui.service cleanly (check ~/.locira/ui-runtime.json for URL)."
    else
      echo "Note: systemd user bus unavailable in current shell; desktop autostart is active and you can also start via scripts/start-locira.sh --background."
    fi
  else
    echo "systemctl not found; XDG desktop autostart installed."
  fi
fi
