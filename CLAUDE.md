# Airglow FM

Lightweight cross-platform (Windows, macOS, Linux) desktop internet radio player.
Tauri 2 + Rust backend, Vue 3 + TypeScript + Tailwind CSS 4 + Pinia frontend, built with Vite.

## Source of truth

- **Design**: the "Glow" design canvas (kept outside the repo; ask the maintainer for it) is
  authoritative for layout, colors and type. Five screens, each in dark and light: player,
  browse/search, filters, station details, equalizer. Window is a 400 × 720 mini player.
  Station names in the mockups are example data. EQ sliders are static in the mockup but must
  be draggable in the app.

## Decisions (don't revisit without asking)

- Tauri, not Electron: small download and memory use.
- Audio plays through Rust (cpal), never through the webview `<audio>` element.
- Station data from the Radio Browser API only, plus stations the user adds by URL (local only, see below). Rules: descriptive user agent
  (`AirglowFM/<version>`), pick a mirror from `all.api.radio-browser.info` with failover,
  report a click (`/json/url/{uuid}`) every time the user starts a directory station.
- Theme is Dark by default; Settings (gear on the player) offers System, Light, Dark. A saved choice is kept.
  `index.html` starts with `class="dark"` and the window's `backgroundColor` is the dark bg, so nothing
  flashes light on startup.
- AAC is decoded by Fraunhofer FDK AAC (HE-AAC support). Its license is not GPL-compatible:
  never relicense the app as GPL, and keep `licenses/FDK-AAC-NOTICE.txt` bundled.
- Out of scope: submitting stations to the public directory, map view.
- TV channels are hidden in Browse and "Surprise me" (`hasVideo` in `lib/codec.ts`, from the codec the directory lists).
- Left out of HLS on purpose: switching quality while playing, encrypted streams, low-latency mode, rewinding.

## Layout

```
src/                      Vue UI
  App.vue                 screen switch (no router; 5 design screens + Add station, Song history, Settings, Language, About, Licenses; Browse kept alive)
  screens/                one component per design screen, Add station (+ next to Favorites; also edits), Song history (clock on the player), plus Settings (gear on the player: theme, equalizer, schedule, language,
                          About), Schedule (from Settings), Language and About (from Settings) and Licenses (from About)
  components/             StationTile (logo + initials fallback), StationRow, FavoritesList (player list: add/remove animation, drag to sort), RecentList (player's Recent tab), NowPlayingBar, ToggleSwitch,
                          DeleteStationDialog (asks before deleting a station added by URL),
                          CategoryPicker (Browse "All countries/…" list),
                          SleepTimer (moon button + menu on the player), WaveBars, EqSlider, TimeField, AppIcon, LanguagePicker (self-contained list, used by the Language screen)
  stores/                 Pinia: player (playback + volume + EQ), library (favorites, recents), theme,
                          history (songs heard, watches the player store),
                          browse (search, genre/country/language picks, Filters options), language,
                          schedule (weekly start/stop times),
                          sleep (sleep timer: minutes left, as the backend reports them),
                          startup ("Play when the computer starts"),
                          tray (sends the tray menu's text, "Close to tray" setting),
                          mediaControls (sends what the system media controls show, handles media keys)
  i18n/index.ts           vue-i18n setup, LANGUAGES (endonyms, sorted), matchLocale (OS tags → our locale)
  locales/*.json          UI strings; en.json is the source (see Translations below)
  lib/names.ts            country/language names in the UI language via Intl.DisplayNames
  lib/errors.ts           maps the Rust side's English error sentences to translated ones (keep in step)
  lib/api.ts              typed wrappers for every Rust command + the player event
  lib/types.ts            TS mirrors of the Rust types (keep in sync)
  lib/persist.ts          tauri-plugin-store files: settings.json, library.json, history.json
  lib/history.ts          song history rules, pure; tested by tests/history.test.mjs
  lib/customStation.ts    stations added by URL: ids, link checks, pure; tested by tests/customStation.test.mjs
  lib/codec.ts            the directory's codec field: TV channels, display name, pure; tested by tests/codec.test.mjs
  lib/reorder.ts          drag-to-sort rules, pure; tested by tests/reorder.test.mjs
  lib/schedule.ts         weekly schedule date logic, pure; tested by tests/schedule.test.mjs
  lib/surprise.ts         "Surprise me" pick, pure; tested by tests/surprise.test.mjs
  lib/about.ts            publisher, website, support email (keep in step with the Flatpak metainfo)
  generated/licenses.json every shipped crate/npm package + license texts; from scripts/gen-licenses.mjs
  styles/main.css         Tailwind + Glow tokens (CSS variables, light in :root, dark in .dark)
src-tauri/src/
  lib.rs                  app setup, plugins, managed state
  commands.rs             the whole invoke surface; keep commands thin
  favorites.rs            favorites export/import: file dialogs (tauri-plugin-dialog, from Rust only), file format, checks
  tray.rs                 tray icon + menu (station, song, Play/Stop, Show window, Hide window while open, Quit), "close to tray"
  schedule_clock.rs       once-a-minute tick for the weekly schedule, only while it is on
  startup/                "Play when the computer starts": login entry per system (linux.rs, windows.rs, macos.rs)
  media_controls/         system media controls + media keys: mpris.rs (Linux, zbus), windows.rs (SMTC),
                          macos.rs (Now Playing)
  audio/                  playback engine (see below)
  radio_browser/          API client, mirror failover (servers.rs), models
src-tauri/tests/fixtures/ short MP3 / AAC / Vorbis / Opus tones for the pipeline tests (songs.ogg: two songs chained;
                          hls/: one tone cut into pieces by ffmpeg, as MPEG-TS and as MP4)
flatpak/                  Flathub manifest, metainfo, desktop file, offline sources (see flatpak/README.md)
docs/screenshots/         README and Flathub screenshots, every main screen in dark and light (800 × 1504)
scripts/                  bump-version.mjs, gen-licenses.mjs, flatpak-sources.sh, linux-dev-desktop-entry.sh
```

## Audio pipeline

```
HTTP (reqwest blocking) → playlist (.pls/.m3u) resolve → ICY metadata strip (icy-metadata), or HLS pieces (`hls/`)
  → Symphonia probe/demux → decode (Symphonia MP3/Vorbis/FLAC, FDK for AAC, libopus for Opus)
  → stereo f32 → rubato resample to device rate → loudness measurement → rtrb ring buffer (one per station)
  → cpal callback: mixer (normalization gain per station, crossfade) → EQ (5 biquads) → volume → limiter → device format
```

- Threads: `audio-control` owns the cpal stream (not `Send`) and frees retired sources; one
  `audio-decoder` thread per station start, stopped via a cancel flag and never joined; the
  cpal callback.
- One output stream stays open for the app's lifetime (reopened on the next play if the device
  errors). `audio/mixer.rs` holds two slots: on a station switch the old station keeps playing
  until the new one has buffered 0.75 s, then they crossfade over 1 s (equal-power). If the new
  station fails first, the old one fades out. A start from silence fades in over 0.75 s, counted
  from its first sound, and Stop fades out over 0.75 s. Retired sources go
  back to the control thread through a queue, so nothing is freed in the callback.
- The cpal callback must stay real-time safe: no allocation, no blocking locks (EQ updates use
  `try_lock` + a version counter), no logging.
- Symphonia's own AAC decoder is deliberately **not** registered (it conflicts with FDK).
- Ogg stations (Vorbis, Opus, FLAC) start a new chained section per song. Symphonia reports that as
  `ResetRequired`: `play_once` picks the track and decoder again and keeps the connection and resampler.
  Their song titles come from the section's comments (`ogg_title`), not from ICY.
- HLS (`audio/hls/`): `source::open_stream` hands an HLS playlist to `hls::open`, which returns an ordinary reader,
  so nothing after the demuxer knows about pieces. `download.rs` is a thread per stream that follows the playlist and
  keeps about two pieces ahead (a bounded channel; dropping the reader stops it). It starts 3 pieces before the live end,
  retries a piece twice, skips missing ones, and gives up after 3 in a row or when nothing new appears, which
  ends in the usual reconnect. `unpack.rs` turns MPEG-TS (`ts.rs`), MP4, ADTS and MP3 pieces into plain audio plus song titles
  (ID3). The playlist and MPEG-TS readers are our own because real streams are often a little off and the crates
  reject or misread those. Quality: the best audio-only one up to 400 kbps, never changed while playing.
  When the format changes mid-stream (adverts), the reader ends and `play_once` goes on with the next one from
  `StreamInfo::sections`, keeping the resampler and, if it fits, the decoder.
- Resampler follows the decoded buffer's rate, not the headers (HE-AAC doubles it).
- Reconnects with backoff (1, 2, 4, 8, then 10 s): up to 4 retries before a station has ever
  played, then for up to 2 minutes after each drop (state `reconnecting`, error "Lost the
  connection to the station"); a connection that lasted 15 s counts as recovered. HTTP reads
  time out after 12 s, so a dead connection is noticed soon after the buffer runs dry.
- The control thread restarts the active station when the system wakes from sleep (a 250 ms
  tick that took 8 s or more of wall-clock time) or when the output device errors
  (not on underruns and other errors the stream survives, `output::needs_reopen`). Stop
  cancels everything; nothing reconnects after it.
- Events to the UI: `player://event`, `{kind: "state" | "title", stationId, ...}`; states are connecting, reconnecting, playing,
  stopped, error. The UI
  ignores events for a station it has switched away from.
- Volume normalization (off by default, a deliberate choice; `audio/loudness.rs`): each decoder thread measures its station
  (BS.1770 / EBU R128 gated loudness over the last 3 minutes) and publishes a gain towards -17 LUFS
  (+10 to -15 dB, boosts limited to 1 dB per second heard); the mixer glides to it (3 dB/s down,
  1 dB/s up). It levels stations, not the dynamics within one. Loudness per station is remembered
  until the app quits. `audio/limiter.rs` (5 ms look-ahead, -1 dBFS) sits after the volume, so it only
  acts when the output would really clip. Off: gain 0 dB and no limiting.
- EQ bands: 60, 230, 910, 3600, 14000 Hz, ±12 dB, Q 0.9, applies to every station.

## Publishing

- Open source under the Mozilla Public License 2.0 (`LICENSE` is the unmodified MPL text; © Nikola
  Josipović and TRI Media, stated in the README). Never GPL (FDK AAC).
- Publisher is TRI Media (https://www.trimedia.rs/, info@trimedia.rs); developer Nikola Josipović.
  Linux ships on Flathub only for now; app id `rs.trimedia.apps.airglow_fm`, built from source
  offline (`flatpak/`). After any lock file change run `scripts/flatpak-sources.sh` and commit
  `flatpak/cargo-sources.json` and `flatpak/node-sources.json` (the Flatpak CI job checks them).
- The version lives only in `package.json`: `tauri.conf.json` points at it and the UI gets it
  through Vite's `define` (`__APP_VERSION__`); `build.rs` passes it to Rust as `AIRGLOW_VERSION`
  (the user agent), so Cargo.toml's version is unused. Bump it with
  `npm run bump <major|minor|patch>` (`scripts/bump-version.mjs`, tested by `tests/bumpVersion.test.mjs`): it also
  updates `package-lock.json`, dates the "Unreleased" part of `CHANGELOG.md` and adds a `<release>` to the
  metainfo, whose list should then be shortened by hand. It never commits or tags.
- Releases: pushing a `v*` tag runs `.github/workflows/release.yml`, which checks the tag against
  `package.json`, builds Linux (.deb, .rpm, AppImage on Ubuntu 22.04) and Windows (NSIS .exe,
  unsigned) and attaches them to a draft GitHub release; the maintainer publishes it by hand.
- After adding, removing or updating a dependency, run `node scripts/gen-licenses.mjs` and commit
  `src/generated/licenses.json` (CI checks it on Linux).

## Conventions

- Rust: edition 2024, `rustfmt.toml` (width 120). `cargo clippy --all-targets -- -D warnings`
  must be clean. Errors to the UI are plain user-facing sentences (see `error.rs`).
- Radio Browser fields keep their API names end to end (`stationuuid`, `url_resolved`, ...).
  Our own types use camelCase on the wire (`#[serde(rename_all = "camelCase")]`).
- Frontend: `<script setup lang="ts">`, Composition API, Pinia setup stores. Style with the
  token classes (`bg-surface`, `text-muted`, `border-line`, `text-accent`, ...) and the
  component classes in `main.css` (`glass-card`, `icon-button`, `pill-button`), not raw hex.
  Both themes must work for every change.
- Accessibility as in the design: real `<button>`s, `aria-label` on icon-only buttons,
  44 px touch targets.
- Persist user data only through `lib/persist.ts`. Saved settings: theme, language, volume, muted, normalizeVolume,
  equalizer, filters, lastStation, recentPicks, closeToTray, schedule, playOnStartup (settings.json); favorites, recents (library.json); songs (history.json). The store plugin
  saves 300 ms after a change and again on exit.

## Translations

- vue-i18n (Composition API, `const { t } = useI18n()`); no hard-coded UI text in components.
  Locales: en (source), de, es, fr, hr, it, ja, pl, pt-BR, ru, sr-Cyrl, sr-Latn, tr, zh-CN.
- Add a key to `src/locales/en.json` first, then to every other file. `npm run check:i18n` fails on a
  missing, extra or unknown key, mismatched `{placeholders}`, or a stale sr-Cyrl.json.
- Edit Serbian only in `sr-Latn.json`; `node scripts/sr-latn-to-cyrl.mjs` writes `sr-Cyrl.json`.
- Don't use `|` or `@` in messages (vue-i18n plural/linked syntax). Messages are precompiled at build
  time (`@intlify/unplugin-vue-i18n`), so the CSP needs no `unsafe-eval`.
- The language follows the OS (`system_locales` command, sys-locale; `@latin` on Linux → sr-Latn)
  until the user picks one on the Language screen. Language names are endonyms, sorted (Serbian Cyrillic right after Serbian Latin), no flags.
- Format numbers and dates with the active locale (`useI18n().locale`), not the webview default.
- New Rust error messages shown to the user need a pattern in `lib/errors.ts` and keys in `errors.*`.
- The Flatpak `.desktop` and `.metainfo.xml` carry translated Comment/Keywords and summary/description
  (`sr` = Cyrillic, `sr@latin`); update them when the store text changes.
- Keep npm `@tauri-apps/*` packages on the same minor version as their Rust crates
  (the Tauri CLI warns on mismatch).

## Commands

```sh
npm install
npm run tauri dev                    # run with hot reload
npx vue-tsc --noEmit                 # type-check UI
npm run build                        # build UI only
npm test                             # UI logic tests (node --test, needs Node 22.18+)
npm run bump <major|minor|patch>     # prepare a release (edits files only)
cd src-tauri
cargo test                           # unit + local-HTTP pipeline tests (no network needed)
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

Linux taskbar icon: the window's Wayland app id is the binary name `airglow-fm` (Tauri's
`enableGtkAppId` is off). The `.deb` desktop file matches it via `StartupWMClass=airglow-fm`;
keep the binary name and that line in step. Dev builds have no desktop file, so they show a
generic icon unless `scripts/linux-dev-desktop-entry.sh` was run.

Linux window chrome: GTK3 (WebKitGTK) can't use server-side decorations on Wayland, so it
draws its own tall header bar that KDE can't replace. `src-tauri/tauri.linux.conf.json` turns
decorations off and makes the window 32 px taller; `components/TitleBar.vue` (shown when
`isDecorated()` is false) draws the Glow title bar with drag, minimize and close. Windows and
macOS keep their native title bars. Window size changes must be made in both config files.
Window size: width fixed at 400; opens 720 tall (752 on Linux) and the user can resize the height
down to 560 (592), so every screen keeps its header and player card fixed and scrolls its list.
On Linux Tauri resizes from a 5 px edge with no cursor; `App.vue` adds `ns-resize` strips there.
The window starts hidden; `fit_to_screen` in `lib.rs` shrinks it to the monitor's work area, then
shows it. Showing it only after setup also matters on Linux: mapped with GTK's frame first, it
keeps the frame's shadow margins as extra size once decorations go off.

Tray: `tray.rs` builds the menu from what the UI sends (`set_tray_info`, already translated) and
sends Play/Stop back as `tray://toggle-play`. The menu always offers "Show window" (unminimize, show, focus), since an open window may be
buried behind others and the tray can't tell (clicking the taskbar takes its focus); "Hide window" is
added while the window is open. Left-click on Windows and macOS hides the window only if it had focus
(or lost it within 700 ms, to the tray click itself), otherwise brings it to the front;
Linux trays (StatusNotifierItem, libayatana-appindicator) only open the menu. "Close to tray"
(Settings) is off by default on every platform (a deliberate choice: closing the window quits, so the radio
never keeps playing unseen); a choice the user saved is kept. The single-instance plugin makes a second launch show the running window, so a window
closed to an invisible tray is never lost (under Flatpak its D-Bus name uses `FLATPAK_ID`). On
Linux the tray image is written to the app cache folder so the host can read it from a Flatpak;
the Flatpak builds libayatana-appindicator from `flatpak/modules/` (copied from Flathub's
shared-modules) and talks to `org.kde.StatusNotifierWatcher`. On macOS a Dock click reopens the
window.

Song history: `stores/history.ts` logs each new title line with station and time, newest first, 500 at
most, only on the computer. Lines without letters or digits, or equal to the station name, don't count
as songs. A station that plays 30 s without a title gets one entry with `line: null` ("No song info from
this station"), replaced if titles arrive after all. The same line on the same station within 15 minutes,
or in the same listen (reconnects), is logged once. "Search online" opens a Google search in the browser.

Surprise me (Browse, above the list): plays a random station from the current search, picks and filters
(`order: "random"`, 50 at a time, `lib/surprise.ts` picks one not heard from it yet). One button on purpose: no
timer, no favorites-only switch. It replaced the "Random" sort order, so `random` stays in the API types only.

Stations added by URL: a normal `Station` record with an id starting `custom-` (`isCustom`, `CUSTOM_ID_PREFIX` in
`commands.rs`), saved only in the favorites. No clicks, votes, online check or directory lookup for them. A link
is saved only after `check_stream` (`audio/check.rs`, 20 s limit) decoded sound from it; the name comes from
`icy-name` unless the user typed one. `url` keeps the typed link (a playlist is resolved on each play). Taking
away the heart deletes the station, so that asks first. Export and import include them.

Weekly schedule: off by default; start and stop times per day, 24-hour, local time. `stores/schedule.ts`
acts only when a start or stop time passes (also one missed during sleep), so a manual Play or Stop
holds until the next one; opening the app during scheduled hours counts as a start. The tick comes from
Rust because webviews throttle timers in hidden windows. If the station fails during scheduled hours
it is retried every minute. Changing the schedule never starts or stops anything by itself.

Sleep timer: `audio/sleep.rs`, counted on the audio control thread (webview timers are throttled when hidden)
and by the wall clock too, so one that ran out while the computer slept stops the radio instead of
letting the wake-up restart it. The fade-out (last 30 s) is a gain of its own in the output callback. Never saved; any stop
cancels it, switching stations or an error doesn't. When it ends, `stores/sleep.ts` also stops the player
store, so the schedule's and the startup's retries (only after an error) don't start the radio again.
The moon sits in the player's top row, where the search button was: Browse opens with the cursor in its search field instead.

Media keys and system media controls: `media_controls/` shows what the UI sends (`set_media_info`:
station, song, state text, logo URL, playing/paused/stopped) in MPRIS (Linux), SMTC (Windows, tied
to the main window's HWND) and Now Playing (macOS), and sends Play, Pause, Toggle and Stop back as
`media://command`; Pause stops (a live stream can't pause). A picked station that isn't playing is
reported as paused, so the Play key resumes it. Next, previous and seeking are off. No keyboard
shortcuts in the app (a deliberate choice; Alt + Up/Down on a focused favorite only sorts the list): media keys come only through these system controls. The MPRIS
name is `org.mpris.MediaPlayer2.<FLATPAK_ID>` in Flatpak (owned without extra finish-args) and
`org.mpris.MediaPlayer2.airglow_fm` elsewhere. Windows and macOS work on the main thread only.

Play on startup: `startup/` registers the app to open at sign-in with `--autostart`; only such a launch
plays the last station (`stores/startup.ts`, retried every 10 s for up to 5 minutes because the network
may not be up), never one by hand. With the weekly schedule on it stays silent outside the scheduled hours. The window opens as usual. The entry is `~/.config/autostart/airglow-fm.desktop`
(Linux), the user's `Run` key (Windows, named after the product so the NSIS uninstaller removes it) or a
launch agent (macOS). In Flatpak the Background portal writes it (no finish-args); it can't be queried, so
there the saved `playOnStartup` is shown, elsewhere the real entry. Release builds rewrite an existing entry
at launch, so it follows a renamed AppImage.

Sorting favorites: `FavoritesList.vue` uses pointer events, not HTML5 drag and drop, and starts after 5 px, so
clicks still work. During a drag it only sets transforms on the row elements; the order changes once, on the drop.
The grip icon shows only on the row being dragged (a deliberate choice), and new favorites still go to the top.
Touch scrolls the list and doesn't sort.

Recent tab (next to Favorites on the player): the last 30 stations played, latest on top, so it can't be
sorted (a deliberate choice: no dragging there). Rows have a heart; on a station added by URL it asks before
deleting, like the player's. The open tab is `playerList` in `stores/library.ts`, kept while the app runs but
not saved; adding a station by URL switches to Favorites. The + shows only on Favorites. The inactive
title is dimmer than `text-muted` on purpose; don't go fainter, its contrast is already about 4:1.
No underline under the open one (a deliberate choice).

Favorites file: Settings exports and imports `{format: "airglow-fm-favorites", version: 1, stations}`. Import
only adds (new stations go below the current favorites, duplicates are skipped). `favorites.rs` checks ids
and links, since the file may come from someone else. Keep tauri-plugin-dialog on its default `gtk3` feature:
GTK's native chooser uses the portal in a Flatpak (no finish-args needed), while `xdg-portal` would switch
zbus to tokio for MPRIS too. Write the picked file directly, not via a temp file and rename (the portal grants only
that file).

Linux builds need `libasound2-dev` plus the Tauri WebKitGTK packages (see README).
Building on Windows/macOS needs a C++ toolchain for FDK AAC, and every system needs CMake for libopus.
