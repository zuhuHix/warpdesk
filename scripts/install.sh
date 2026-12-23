#!/usr/bin/env bash
# WarpDesk — 1-command interactive Linux (X11) installer
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/zuhuHix/warpdesk/main/scripts/install.sh | bash
#   or: ./scripts/install.sh
set -euo pipefail

REPO_URL="https://github.com/zuhuHix/warpdesk.git"
SRC_DIR="${WARPDESK_SRC:-$HOME/.local/share/warpdesk}"
BIN_DIR="$HOME/.local/bin"
CFG_PATH="$HOME/.config/warpdesk.conf"
UNIT_DIR="$HOME/.config/systemd/user"
AUTOSTART_DIR="$HOME/.config/autostart"
APPS_DIR="$HOME/.local/share/applications"

BOLD='\033[1m'
CYAN='\033[36m'
GREEN='\033[32m'
YELLOW='\033[33m'
RED='\033[31m'
RESET='\033[0m'

info()  { printf "${CYAN}==>${RESET} ${BOLD}%s${RESET}\n" "$*"; }
ok()    { printf "${GREEN}  ✓${RESET} %s\n" "$*"; }
warn()  { printf "${YELLOW}  !${RESET} %s\n" "$*"; }
err()   { printf "${RED}  ✗${RESET} %s\n" "$*" >&2; }

prompt() {
  local label="$1" default="$2" var=""
  if [ -n "$default" ]; then
    printf "  %s [${BOLD}%s${RESET}]: " "$label" "$default" >&2
  else
    printf "  %s: " "$label" >&2
  fi
  IFS= read -r var </dev/tty || var=""
  printf '%s' "${var:-$default}"
}

printf "\n${BOLD}${CYAN}  WarpDesk${RESET} — Instant, borderless remote desktop switcher for Linux (X11)\n\n"

# 1. Locate or clone repository
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" 2>/dev/null && pwd || true)"
if [ -n "$SCRIPT_DIR" ] && [ -f "$SCRIPT_DIR/../Cargo.toml" ] && grep -q 'name = "warpdesk"' "$SCRIPT_DIR/../Cargo.toml" 2>/dev/null; then
  WORKDIR="$(cd "$SCRIPT_DIR/.." && pwd)"
  ok "Using local repository at $WORKDIR"
else
  info "Fetching WarpDesk source..."
  command -v git >/dev/null 2>&1 || { err "git is required to clone WarpDesk."; exit 1; }
  if [ -d "$SRC_DIR/.git" ]; then
    git -C "$SRC_DIR" pull --ff-only
  else
    mkdir -p "$(dirname "$SRC_DIR")"
    git clone --depth 1 "$REPO_URL" "$SRC_DIR"
  fi
  WORKDIR="$SRC_DIR"
  ok "Ready at $WORKDIR"
fi

# 2. Check build & runtime dependencies
info "Checking dependencies..."

if ! command -v cargo >/dev/null 2>&1; then
  err "Rust (cargo) is required to compile the zero-dependency daemon."
  printf "    Install Rust quickly with:\n      curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh\n"
  exit 1
fi
ok "Rust toolchain found ($(cargo --version))"

# FreeRDP check (native xfreerdp3 / xfreerdp OR rootless Flatpak Remmina)
HAS_FREERDP=0
if command -v xfreerdp3 >/dev/null 2>&1; then
  ok "Native xfreerdp3 found"
  HAS_FREERDP=1
elif command -v xfreerdp >/dev/null 2>&1; then
  ok "Native xfreerdp found"
  HAS_FREERDP=1
elif command -v flatpak >/dev/null 2>&1 && flatpak info org.remmina.Remmina >/dev/null 2>&1; then
  ok "FreeRDP via Flatpak (org.remmina.Remmina) found"
  HAS_FREERDP=1
fi

if [ "$HAS_FREERDP" -eq 0 ]; then
  if command -v flatpak >/dev/null 2>&1; then
    warn "FreeRDP not found. Installing org.remmina.Remmina via user Flatpak (no sudo required)..."
    flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
    flatpak install --user -y flathub org.remmina.Remmina
    ok "Installed FreeRDP (Flatpak org.remmina.Remmina)"
  else
    warn "No xfreerdp or flatpak found. Install FreeRDP 3 with your package manager (e.g. freerdp / freerdp3-x11)."
  fi
fi

for opt_cmd in secret-tool zenity notify-send iw nmcli; do
  if ! command -v "$opt_cmd" >/dev/null 2>&1; then
    warn "Optional tool '$opt_cmd' not found (recommended for keyring/notifications/Wi-Fi detection)."
  fi
done

# 3. Build Rust release binary
info "Building WarpDesk (zero-dependency Rust release binary)..."
(cd "$WORKDIR" && cargo build --release)
mkdir -p "$BIN_DIR" "$UNIT_DIR" "$AUTOSTART_DIR" "$APPS_DIR"
cp -f "$WORKDIR/target/release/warpdesk" "$BIN_DIR/warpdesk"
chmod +x "$BIN_DIR/warpdesk"
cp -f "$WORKDIR/tray/warpdesk-tray" "$BIN_DIR/warpdesk-tray"
chmod +x "$BIN_DIR/warpdesk-tray"
ok "Installed $BIN_DIR/warpdesk and $BIN_DIR/warpdesk-tray"

# 4. Interactive target configuration (skips if config already exists unless user opts in)
WRITE_CFG=1
if [ -f "$CFG_PATH" ]; then
  ans="$(prompt "Config already exists at $CFG_PATH. Keep existing? (Y/n)" "Y")"
  if [[ "$ans" =~ ^[Yy]$ ]]; then
    WRITE_CFG=0
    ok "Keeping existing $CFG_PATH"
  fi
fi

TARGET_NAME="workstation"
HOTKEY="h"

if [ "$WRITE_CFG" -eq 1 ]; then
  info "Quick setup (4 questions)..."

  # Show Tailscale Windows hosts as helpful suggestions if available
  if command -v tailscale >/dev/null 2>&1; then
    TS_WIN="$(tailscale status 2>/dev/null | awk '$4=="windows"{printf "    %-16s %s\n", $1, $2}' || true)"
    if [ -n "$TS_WIN" ]; then
      printf "  Detected Tailscale Windows PCs:\n%s\n" "$TS_WIN"
    fi
  fi

  TARGET_NAME="$(prompt "Short target name (lowercase, no spaces)" "workstation" | tr '[:upper:]' '[:lower:]' | tr -cd 'a-z0-9_-')"
  TARGET_NAME="${TARGET_NAME:-workstation}"
  HOST_IP="$(prompt "Windows Tailscale or LAN IP (e.g. 100.64.0.10)" "")"
  RDP_USER="$(prompt "Windows local username" "$USER")"
  HOTKEY="$(prompt "Shortcut letter for Super+Shift+<key>" "h" | tr '[:upper:]' '[:lower:]' | cut -c1)"
  HOTKEY="${HOTKEY:-h}"

  mkdir -p "$(dirname "$CFG_PATH")"
  cat > "$CFG_PATH" <<EOF
# WarpDesk configuration (~/.config/warpdesk.conf)
# workspace is 0-indexed (4 = Workspace 5).

[general]
auto_warm = false

[${TARGET_NAME}]
protocol = rdp
host_ip = ${HOST_IP}
host_name = ${TARGET_NAME}
rdp_user = ${RDP_USER}
rdp_domain = .
rdp_mode = auto
hotkey = ${HOTKEY}
workspace = 4
auto_warm = false
EOF
  ok "Wrote $CFG_PATH"
else
  # Read first target & hotkey from existing config for shortcuts
  TARGET_NAME="$(awk -F'[][]' '/^\[/{s=tolower($2); if(s!="general"){print s; exit}}' "$CFG_PATH" || echo "workstation")"
  HOTKEY="$(awk -v sec="[$TARGET_NAME]" 'tolower($0)==sec{f=1;next} /^\[/{f=0} f && /^hotkey/{gsub(/.*=|[[:space:]]/,""); print tolower($0); exit}' "$CFG_PATH" || echo "h")"
  HOTKEY="${HOTKEY:-h}"
fi

# 5. Install systemd user daemon, tray autostart, and app menu launcher
info "Installing systemd user service & desktop integration..."
cp -f "$WORKDIR/systemd/warpdesk.service" "$UNIT_DIR/warpdesk.service"
systemctl --user daemon-reload
systemctl --user enable --now warpdesk.service
ok "Enabled and started warpdesk.service"

cat > "$AUTOSTART_DIR/warpdesk-tray.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=WarpDesk Tray
Exec=$BIN_DIR/warpdesk-tray
Icon=preferences-desktop-remote-desktop
Terminal=false
EOF

cat > "$APPS_DIR/warpdesk.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=WarpDesk (${TARGET_NAME})
Comment=Instant borderless RDP with auto Wi-Fi quality detection
Exec=$BIN_DIR/warpdesk focus ${TARGET_NAME}
Icon=preferences-desktop-remote-desktop
Terminal=false
Categories=Network;RemoteAccess;
EOF
update-desktop-database "$APPS_DIR" 2>/dev/null || true

# Start tray cleanly in background if X11 display is active
if [ -n "${DISPLAY:-}" ]; then
  for pid in $(pgrep -f '[w]arpdesk-tray' || true); do
    kill "$pid" 2>/dev/null || true
  done
  setsid -f "$BIN_DIR/warpdesk-tray" </dev/null >/dev/null 2>&1 || true
fi

# 6. Auto-bind desktop keyboard shortcuts (Cinnamon & GNOME)
info "Configuring keyboard shortcuts..."
DESK="${XDG_CURRENT_DESKTOP:-}"
if [[ "$DESK" == *"Cinnamon"* ]] && command -v dconf >/dev/null 2>&1; then
  CUR_LIST="$(dconf read /org/cinnamon/desktop/keybindings/custom-list 2>/dev/null || echo "@as []")"
  python3 - "$CUR_LIST" "$BIN_DIR" "$TARGET_NAME" "$HOTKEY" <<'PY'
import ast, subprocess, sys
cur_raw, bin_dir, target, hk = sys.argv[1:]
try:
    items = ast.literal_eval(cur_raw) if cur_raw.startswith('[') else []
except Exception:
    items = []
for key in ("warpdesk-focus", "warpdesk-local"):
    if key not in items:
        items.append(key)
base = "/org/cinnamon/desktop/keybindings/custom-keybindings"
subprocess.run(["dconf", "write", "/org/cinnamon/desktop/keybindings/custom-list", repr(items)], check=True)
subprocess.run(["dconf", "write", f"{base}/warpdesk-focus/name", repr(f"WarpDesk: {target}")], check=True)
subprocess.run(["dconf", "write", f"{base}/warpdesk-focus/command", repr(f"{bin_dir}/warpdesk focus {target}")], check=True)
subprocess.run(["dconf", "write", f"{base}/warpdesk-focus/binding", repr([f"<Super><Shift>{hk}"])], check=True)
subprocess.run(["dconf", "write", f"{base}/warpdesk-local/name", repr("WarpDesk: Back to Local Desktop")], check=True)
subprocess.run(["dconf", "write", f"{base}/warpdesk-local/command", repr(f"{bin_dir}/warpdesk local")], check=True)
subprocess.run(["dconf", "write", f"{base}/warpdesk-local/binding", repr(["<Control><Alt><Shift>q"])], check=True)
PY
  ok "Bound Cinnamon shortcuts: Super+Shift+${HOTKEY^^} and Ctrl+Alt+Shift+Q"
elif [[ "$DESK" == *"GNOME"* ]] && command -v gsettings >/dev/null 2>&1; then
  python3 - "$BIN_DIR" "$TARGET_NAME" "$HOTKEY" <<'PY'
import ast, subprocess, sys
bin_dir, target, hk = sys.argv[1:]
schema = "org.gnome.settings-daemon.plugins.media-keys"
cur = subprocess.check_output(["gsettings", "get", schema, "custom-keybindings"], text=True).strip()
items = ast.literal_eval(cur) if cur.startswith('[') else []
p1 = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/warpdesk-focus/"
p2 = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/warpdesk-local/"
for p in (p1, p2):
    if p not in items:
        items.append(p)
subprocess.run(["gsettings", "set", schema, "custom-keybindings", repr(items)], check=True)
for p, name, cmd, bind in [
    (p1, f"WarpDesk: {target}", f"{bin_dir}/warpdesk focus {target}", f"<Super><Shift>{hk}"),
    (p2, "WarpDesk: Back to Local Desktop", f"{bin_dir}/warpdesk local", "<Control><Alt><Shift>q"),
]:
    sub = f"org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:{p}"
    subprocess.run(["gsettings", "set", sub, "name", name], check=True)
    subprocess.run(["gsettings", "set", sub, "command", cmd], check=True)
    subprocess.run(["gsettings", "set", sub, "binding", bind], check=True)
PY
  ok "Bound GNOME shortcuts: Super+Shift+${HOTKEY^^} and Ctrl+Alt+Shift+Q"
else
  warn "Bind these two shortcuts in your window manager:"
  printf "    Super+Shift+%s      ->  %s/warpdesk focus %s\n" "${HOTKEY^^}" "$BIN_DIR" "$TARGET_NAME"
  printf "    Ctrl+Alt+Shift+Q   ->  %s/warpdesk local\n" "$BIN_DIR"
fi

# 7. Check evdev input group permission (needed to exit fullscreen when RDP grabs X11 keyboard)
if ! id -nG "$USER" | grep -qw input; then
  warn "To let Ctrl+Alt+Shift+Q escape fullscreen RDP keyboard grabs, add yourself to the 'input' group:"
  printf "    ${BOLD}sudo usermod -aG input %s${RESET}  (then log out and back in once)\n" "$USER"
else
  ok "User '$USER' is in the 'input' group (evdev fullscreen escape ready)"
fi

# 8. Live network probe check
info "Running quick network probe..."
"$BIN_DIR/warpdesk" netcheck "$TARGET_NAME" || true

printf "\n${GREEN}${BOLD}Done!${RESET} Press ${BOLD}Super+Shift+%s${RESET} to jump into ${BOLD}%s${RESET}, and ${BOLD}Ctrl+Alt+Shift+Q${RESET} to snap back.\n" "${HOTKEY^^}" "$TARGET_NAME"
printf "First login saves your Windows password encrypted in your OS keyring.\n\n"
