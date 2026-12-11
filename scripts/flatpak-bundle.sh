#!/usr/bin/env bash
# Builds the Linux release binary and packs it with the desktop file, metainfo, icons and
# license notices into dist-flatpak/airglow-fm-<version>-linux-<arch>.tar.gz. The tarball is
# laid out like the Flatpak's /app, and the manifest in flatpak/ installs it as is.
#
#   scripts/flatpak-bundle.sh            build and pack
#   scripts/flatpak-bundle.sh --no-build pack an existing src-tauri/target/release/airglow-fm
#
# Needs the normal Linux build prerequisites (README) and `npm ci` already run.
set -euo pipefail

app_id="rs.trimedia.apps.airglow_fm" # Matches the file names in flatpak/
repo="$(cd "$(dirname "$0")/.." && pwd)"
version="$(node -p "require('$repo/package.json').version")"
arch="$(uname -m)"
out="$repo/dist-flatpak"
name="airglow-fm-$version-linux-$arch"

if [ "${1:-}" != "--no-build" ]; then
  (cd "$repo" && npx tauri build --no-bundle)
fi

bin="$repo/src-tauri/target/release/airglow-fm"
[ -x "$bin" ] || { echo "No release binary at $bin" >&2; exit 1; }

stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
root="$stage/$name"
install -Dm755 "$bin" "$root/bin/airglow-fm"
install -Dm644 "$repo/flatpak/$app_id.desktop" "$root/share/applications/$app_id.desktop"
install -Dm644 "$repo/flatpak/$app_id.metainfo.xml" "$root/share/metainfo/$app_id.metainfo.xml"
install -Dm644 "$repo/assets/icon/airglow-fm.svg" "$root/share/icons/hicolor/scalable/apps/$app_id.svg"
install -Dm644 "$repo/src-tauri/icons/128x128.png" "$root/share/icons/hicolor/128x128/apps/$app_id.png"
install -Dm644 "$repo/src-tauri/icons/128x128@2x.png" "$root/share/icons/hicolor/256x256/apps/$app_id.png"
install -Dm644 "$repo/src-tauri/icons/icon.png" "$root/share/icons/hicolor/512x512/apps/$app_id.png"
install -Dm644 "$repo/licenses/FDK-AAC-NOTICE.txt" "$root/share/licenses/$app_id/FDK-AAC-NOTICE.txt"
install -Dm644 "$repo/THIRD_PARTY_NOTICES.md" "$root/share/licenses/$app_id/THIRD_PARTY_NOTICES.md"

mkdir -p "$out"
tar -C "$stage" --owner=0 --group=0 --sort=name -czf "$out/$name.tar.gz" "$name"
(cd "$out" && sha256sum "$name.tar.gz" | tee "$name.tar.gz.sha256")
