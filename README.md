# Airglow FM

A lightweight, cross-platform desktop internet radio player for Windows, macOS and Linux.
Stations come from the community [Radio Browser](https://www.radio-browser.info/) directory.

Built with [Tauri 2](https://tauri.app/) (Rust) and Vue 3 + TypeScript + Tailwind CSS.
Audio is decoded and played in Rust, not in the webview, so playback behaves the same on
every system.

## Status

Early development. Working now: search by name, browse by genre, country and language,
filters (sort, codec, minimum bitrate, hide broken stations), station details with voting
and copy stream link, play a station with live song titles, volume and mute, a 5-band
equalizer, favorites and recently played (saved locally), light/dark theme.

## Development

Prerequisites:

- Rust (stable, 1.85+) and Node.js 20+
- Platform packages from the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).
  On Debian/Ubuntu also `libasound2-dev` for audio output:

  ```sh
  sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev \
    libssl-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev pkg-config
  ```

- A C++ compiler (the FDK AAC decoder is compiled from source): MSVC Build Tools on
  Windows, Xcode Command Line Tools on macOS, `build-essential` on Linux.

```sh
npm install
npm run tauri dev       # run the app with hot reload
npm run tauri build     # release build and installers
```

On Linux under Wayland, a dev build shows a generic icon in the taskbar because there is
no installed `.desktop` file for it (installed `.deb`/`.rpm` builds have one). To see the
real icon while developing, run `scripts/linux-dev-desktop-entry.sh` once
(`--remove` to undo).

Checks (also run in CI):

```sh
npx vue-tsc --noEmit
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

## Linux: Flatpak

Airglow FM is published on Flathub as `rs.trimedia.apps.airglow_fm`. Packaging, local test
builds and the release steps are in [flatpak/README.md](flatpak/README.md).

## Licenses

Third-party notices, including the Fraunhofer FDK AAC license, are in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). The app lists every bundled open-source
component with its license under About → Open-source licenses. That list is generated: run
`node scripts/gen-licenses.mjs` after changing dependencies.
