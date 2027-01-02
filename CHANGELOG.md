# Changelog

All notable changes to Airglow FM. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the project uses [Semantic Versioning](https://semver.org/). Release notes for Flathub live in
`flatpak/rs.trimedia.apps.airglow_fm.metainfo.xml`; keep the two in step.

## [Unreleased]

### Added

- HLS stations, which many large broadcasters use, show up in Browse and play. You can also add one by
  URL (a .m3u8 link). Encrypted ones don't play.
- Opus stations play.
- Song titles on Ogg stations (Vorbis, Opus and FLAC), which send them inside the stream.
- Recently played stations: a "Recent" tab next to Favorites on the player lists the last 30 stations
  you played, the latest on top. The heart on a row saves a station to your favorites.
- "Surprise me" on Browse plays a random station from what is selected there: the search, genre,
  country, language and filters. With nothing selected it can be any station. Click again for another.
- Song history: the clock button on the player lists the songs you heard by day, with the artist,
  station and time. Click a song to copy its title or search for it online. A station that sends no
  song titles gets one line saying so. The last 500 songs are saved, only on your computer, and the
  trash button clears them.
- Weekly schedule (Settings, Playback): starts the last station and stops it at the times you set
  for each day of the week. Off by default. It works while the app is running, in its window or in
  the tray. Opening the app during the scheduled hours starts the station.
- Sleep timer: the moon button at the top of the player stops the radio after 15, 30, 45, 60
  or 90 minutes, fading it out over the last 30 seconds, and shows the minutes left. Stop or quitting
  the app cancels it; switching stations doesn't. With the weekly schedule on, the radio stays off
  until the next scheduled start.
- Volume normalization in Settings, off by default: stations play at a similar loudness, so you
  don't have to reach for the volume when you switch. It makes most stations a little quieter.
- "Play when the computer starts" in Settings, off by default: Airglow FM opens when you sign in
  and plays the last station. If the network isn't up yet, it keeps trying for five minutes.
  Opening the app by hand doesn't start the radio, except during the weekly schedule's hours.
  While the schedule is on, signing in outside its hours opens the app without playing.
- Export and import favorites (Settings, Favorites): save them to a file as a backup or to move them
  to another computer. Importing adds the file's stations below the favorites you already have and
  skips the ones already there.
- Sort your favorites: press a station in the player's list and drag it up or down. The list scrolls
  by itself near its edges, Esc puts the station back, and the new order is saved right away. With
  the keyboard, Alt + Up/Down moves the focused station.
- Add your own stations by URL: the + next to Favorites takes a direct stream or a .pls or .m3u
  playlist link, tests it and fills in the station's name if it sends one. Your stations are saved in
  your favorites, only on your computer, and can be edited or deleted from their details. Browse
  offers the same when a search finds nothing.

### Changed

- The search button on the player is gone: Browse now opens with the cursor in the search field.
- The equalizer moved from the player's top row to Settings, under Playback, where its row says
  whether it is on.
- The "Random" sort order in Filters is gone; "Surprise me" on Browse replaces it. If you had it
  selected, the list goes back to "Popular".
- The dark theme is now the default. A theme you already picked in Settings is kept, and System
  (follow the desktop's theme) and Light are still there.
- "Close to tray" is now off by default on every platform (it was on for Windows and macOS), so
  closing the window quits the app. The tray icon stays, the switch is still in Settings, and a
  choice you already saved is kept.
- The tray menu always offers "Show window", which brings the window to the front even when it is
  open but buried behind other windows; "Hide window" is listed next to it while the window is
  open. Left-clicking the tray icon (Windows, macOS) hides the window only if it was in front.
- Adding or removing a favorite on the player animates the list: the row slides in or out and the
  others make room, instead of jumping. It stays still if your system is set to reduce motion.
- Play fades the sound in and Stop fades it out, over three quarters of a second each. Before, Play
  started at full volume and the fade on Stop was too short to notice.

### Fixed

- Ogg stations no longer reconnect, with a possible gap in the sound, each time the song changes.
- A station could stay silent while its song title showed, usually on the first Play after opening
  the app, until you stopped it and played it again.
- Low-bitrate stations (about 64 kbps and below) no longer go quiet for a few seconds shortly after
  they start.

## [1.1.0] - 2026-12-11

### Added

- Media keys and the system media controls: the Play/Pause and Stop keys work, and the station,
  the current song and Play/Pause/Stop appear in the desktop's media player (MPRIS: the KDE and
  GNOME panels and lock screen), the Windows media flyout and lock screen, and macOS Control
  Center / Now Playing. A live stream can't pause, so Pause stops it, like the player's button.
  The app adds no keyboard shortcuts of its own.

## [1.0.0] - 2026-12-11

First public release, under the Mozilla Public License 2.0.

### Player

- Internet radio from the community [Radio Browser](https://www.radio-browser.info/) directory,
  with mirror failover.
- Plays MP3, AAC and HE-AAC (Fraunhofer FDK AAC), Ogg Vorbis and FLAC streams, including
  `.pls` and `.m3u` playlists. Audio plays natively through the system output, not the webview.
- Live song titles from the stream (ICY metadata).
- Crossfade when switching stations, and a short fade out on stop.
- Five-band equalizer with presets.
- Reconnects by itself when the stream drops: retries with backoff for up to two minutes,
  shows "Reconnecting…", and restarts the station after the computer wakes from sleep or the
  audio device changes.

### Stations

- Search by name, browse by genre, country and language, and filter by codec and bitrate.
- Favorites and recently played stations; station details with voting.

### Desktop

- Tray icon with the current station and song, Play/Stop, Show/Hide window and Quit.
- "Close to tray" in Settings: on by default on Windows and macOS, off on Linux.
- Launching the app again brings the running window back.
- Light and dark themes following the system, or picked in Settings.
- 14 languages: English, German, Spanish, French, Croatian, Italian, Japanese, Polish,
  Portuguese (Brazil), Russian, Serbian (Cyrillic and Latin), Turkish and Chinese (Simplified).
- Windows, macOS and Linux (Flathub).

[1.1.0]: https://github.com/mcrio/Mcrio.AirglowFM/releases/tag/v1.1.0
[1.0.0]: https://github.com/mcrio/Mcrio.AirglowFM/releases/tag/v1.0.0
