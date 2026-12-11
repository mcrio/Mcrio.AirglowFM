#!/usr/bin/env sh
# Gives `npm run tauri dev` the real app icon in the Linux taskbar.
#
# On Wayland, the taskbar icon comes from the .desktop file whose name or StartupWMClass
# matches the window's app id. The app id is the binary name, "airglow-fm". Installed
# builds (.deb/.rpm) ship that desktop file; a dev build has none, so GNOME shows its
# generic icon. This installs a user-local entry (no sudo). Remove it with --remove.
set -eu

repo="$(cd "$(dirname "$0")/.." && pwd)"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
entry="$apps/airglow-fm-dev.desktop"

if [ "${1:-}" = "--remove" ]; then
  rm -f "$entry"
  echo "Removed $entry"
  exit 0
fi

mkdir -p "$apps"
cat > "$entry" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Airglow FM (dev)
Comment=Development build of Airglow FM
Exec=$repo/src-tauri/target/debug/airglow-fm
Icon=$repo/src-tauri/icons/icon.png
StartupWMClass=airglow-fm
Categories=AudioVideo;Audio;Music;
Terminal=false
DESKTOP

command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$apps" || true
echo "Installed $entry. Restart 'npm run tauri dev' to see the icon."
