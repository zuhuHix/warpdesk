#!/usr/bin/env bash
# WarpDesk — clean uninstaller
set -euo pipefail

echo "Stopping WarpDesk daemon & tray..."
systemctl --user disable --now warpdesk.service 2>/dev/null || true
for pid in $(pgrep -f '[w]arpdesk-tray' || true); do
  kill "$pid" 2>/dev/null || true
done

rm -f "$HOME/.local/bin/warpdesk" \
      "$HOME/.local/bin/warpdesk-tray" \
      "$HOME/.config/systemd/user/warpdesk.service" \
      "$HOME/.config/autostart/warpdesk-tray.desktop" \
      "$HOME/.local/share/applications/warpdesk.desktop"

systemctl --user daemon-reload 2>/dev/null || true
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true

echo "Removed WarpDesk binaries, service, and tray."
echo "Your config (~/.config/warpdesk.conf) and source (~/.local/share/warpdesk) were preserved; delete them manually if desired."
