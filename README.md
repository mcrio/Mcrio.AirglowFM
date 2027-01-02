# Airglow FM

A small, fast internet radio player for Linux, Windows and macOS. Search tens of thousands of
stations from the community [Radio Browser](https://www.radio-browser.info/) directory, browse by
genre, country and language, and keep your favorites one click away.

| | Player | Browse | Equalizer | About |
| --- | :---: | :---: | :---: | :---: |
| **Dark** | <img src="docs/screenshots/player-dark.png" width="190" alt="Player, dark theme" /> | <img src="docs/screenshots/browse-dark.png" width="190" alt="Browse, dark theme" /> | <img src="docs/screenshots/equalizer-dark.png" width="190" alt="Equalizer, dark theme" /> | <img src="docs/screenshots/about-dark.png" width="190" alt="About, dark theme" /> |
| **Light** | <img src="docs/screenshots/player-light.png" width="190" alt="Player, light theme" /> | <img src="docs/screenshots/browse-light.png" width="190" alt="Browse, light theme" /> | <img src="docs/screenshots/equalizer-light.png" width="190" alt="Equalizer, light theme" /> | <img src="docs/screenshots/about-light.png" width="190" alt="About, light theme" /> |

The theme is dark by default; pick System or Light under Settings (the gear) to change it.
Screenshots show the Linux build with its Glow title bar; Windows and macOS use the native title
bar. Station names are sample data.

## Features

- Search by name, or browse by genre, country and language
- Weekly schedule: starts and stops the radio at the times you set for each day, handy for shops,
  offices and cafés
- "Surprise me": play a random station from whatever you are browsing
- Add stations that aren't in the directory by their stream URL
- Filters: sort order, codec, minimum bitrate, hide stations that are offline
- Live song titles from the stream (ICY metadata)
- Smooth 1-second crossfade when you switch stations
- Optional volume normalization, so loud and quiet stations play at a similar level
- Five-band equalizer with presets
- Favorites (drag to sort) and recently played, saved locally; export and import favorites as a file
- Sleep timer that fades the radio out
- Song history with copy and online search, saved locally
- Light and dark themes that follow your system
- Plays MP3, AAC and HE-AAC, Ogg Vorbis, Opus and FLAC streams, and HLS stations
- Reconnects by itself after network drops and sleep
- Tray icon with playback controls; optionally keeps playing when the window is closed
- Can start with your computer and play the last station
- Media keys, and the station and song in your desktop's media controls and lock screen
- 14 languages

See [CHANGELOG.md](CHANGELOG.md) for what changed in each release.

Airglow FM is built with [Tauri 2](https://tauri.app/): a Rust core and a Vue 3 + TypeScript +
Tailwind CSS interface in a fixed 400 × 720 mini-player window. Audio is fetched, decoded,
resampled, equalized and played in Rust (Symphonia, Fraunhofer FDK AAC, rubato, cpal), not in the
webview, so playback behaves the same on every system and uses little memory.

## Install

Installers are attached to each [GitHub release](https://github.com/mcrio/mcrio.airglowfm/releases):

- **Windows:** the `x64-setup.exe` installer. It is not code-signed yet, so SmartScreen may warn
  before it runs.
- **Linux:** `.deb` (Debian, Ubuntu, Mint), `.rpm` (Fedora, openSUSE) or `.AppImage` (any
  distribution). Flathub (`rs.trimedia.apps.airglow_fm`) is coming soon.
- **macOS:** build from source for now (below).

## Build from source

Prerequisites:

- Rust (stable, 1.85+) and Node.js 20+
- Platform packages from the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).
  On Debian/Ubuntu also `libasound2-dev` for audio output:

  ```sh
  sudo apt install libwebkit2gtk-4.1-dev build-essential cmake curl wget file libxdo-dev \
    libssl-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev pkg-config
  ```

- A C++ compiler and CMake (the FDK AAC and Opus decoders are compiled from source): MSVC Build
  Tools on Windows (they include CMake), Xcode Command Line Tools and `brew install cmake` on macOS,
  `build-essential` and `cmake` on Linux.

```sh
git clone https://github.com/mcrio/Mcrio.AirglowFM.git
cd Mcrio.AirglowFM
npm install
npm run tauri dev       # run the app with hot reload
npm run tauri build     # release build and installers (src-tauri/target/release/bundle)
```

On Linux under Wayland, a dev build shows a generic icon in the taskbar because there is
no installed `.desktop` file for it (installed builds have one). To see the real icon while
developing, run `scripts/linux-dev-desktop-entry.sh` once (`--remove` to undo).

### Flatpak

```sh
flatpak install flathub org.gnome.Sdk//51 org.freedesktop.Sdk.Extension.rust-stable//26.08 \
  org.freedesktop.Sdk.Extension.node24//26.08 org.flatpak.Builder
cd flatpak
flatpak run org.flatpak.Builder --user --install --force-clean build-dir rs.trimedia.apps.airglow_fm.yml
flatpak run rs.trimedia.apps.airglow_fm
```

Details, including how releases reach Flathub, are in [flatpak/README.md](flatpak/README.md).

## Checks

Also run in CI:

```sh
npx vue-tsc --noEmit
node scripts/gen-licenses.mjs --check
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

After changing dependencies, regenerate the license list (`node scripts/gen-licenses.mjs`) and
the Flatpak offline sources (`scripts/flatpak-sources.sh`).

## Releasing

```sh
npm run bump patch     # or minor, or major
```

This raises the version in `package.json` and `package-lock.json`, turns "Unreleased" in
`CHANGELOG.md` into the new version, and adds the release to the Flatpak metainfo with the first
sentence of each changelog entry. Shorten that list, since it is the store text on Flathub. The
command doesn't commit or tag.

After merging, push a matching tag (`git tag v1.2.3 && git push origin v1.2.3`). The Release workflow builds
the Linux and Windows installers, attaches them to a **draft** GitHub release with the changelog
entry as its notes, and stops there: review the draft and publish it by hand.

To try the installers before tagging, open the **Actions** tab, pick **Build test installers (no
release)**, click **Run workflow**, choose the branch and the platforms, and start it. It builds
the same Linux and Windows installers without a tag, version check or release; download them from
the run's **Artifacts** section (kept for 14 days).

## License

Copyright © 2026 Nikola Josipović and TRI Media.

Airglow FM is free software under the [Mozilla Public License 2.0](LICENSE):

> This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy
> of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

In short: you may use, share and build on Airglow FM, also inside other products, but if you
distribute a modified version of its files, those files stay under the MPL and their source must
be available.

It includes the Fraunhofer FDK AAC decoder, which has its own license and grants no patent
rights; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Because of it, Airglow FM must not
be relicensed under the GPL. The app lists every bundled open-source component under
About → Licenses.

Station data comes from [Radio Browser](https://www.radio-browser.info/), which is not
affiliated with Airglow FM.

Developed by Nikola Josipović, published by [TRI Media](https://www.trimedia.rs/).
Questions and support: info@trimedia.rs or [open an issue](https://github.com/mcrio/Mcrio.AirglowFM/issues).
