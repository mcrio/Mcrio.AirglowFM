#!/usr/bin/env bash
# Regenerates flatpak/cargo-sources.json and flatpak/node-sources.json from the lock files, so
# the Flatpak can build offline. Run it after any change to src-tauri/Cargo.lock or
# package-lock.json (the Flatpak CI job fails if they are out of date).
#
# Needs Python 3.10+ and git. Tools come from github.com/flatpak/flatpak-builder-tools.
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

git clone -q --depth 1 https://github.com/flatpak/flatpak-builder-tools.git "$work/tools"
python3 -m venv "$work/venv"
"$work/venv/bin/pip" -q install tomlkit aiohttp "$work/tools/node"

"$work/venv/bin/python" "$work/tools/cargo/flatpak-cargo-generator.py" \
  "$repo/src-tauri/Cargo.lock" -o "$repo/flatpak/cargo-sources.json"

# The npm generator must not see a node_modules folder, so run it on a copy of the lock file.
mkdir "$work/npm"
cp "$repo/package.json" "$repo/package-lock.json" "$work/npm/"
(cd "$work/npm" && "$work/venv/bin/flatpak-node-generator" npm package-lock.json -o "$repo/flatpak/node-sources.json")

echo "Updated flatpak/cargo-sources.json and flatpak/node-sources.json"
