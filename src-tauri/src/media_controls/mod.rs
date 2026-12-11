//! The operating system's media controls: MPRIS on Linux (panel and lock screen players, media
//! keys), System Media Transport Controls on Windows (volume flyout, lock screen, media keys) and
//! Now Playing on macOS (Control Center, media keys). They show the station and song and offer
//! Play, Pause and Stop. A live stream can't pause, so Pause stops it, like the player's own button.
//!
//! The media keys reach the app through these controls, never as keyboard shortcuts of its own.
//!
//! The UI owns the player state and the translations, so it sends what to show through
//! `set_media_info`; the buttons go back to the UI as `media://command` events. Raise and Quit
//! (MPRIS only) are handled here.

use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Runtime};

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
#[cfg(target_os = "linux")]
#[path = "mpris.rs"]
mod platform;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;
#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
mod platform {
    pub fn start<R: tauri::Runtime>(_app: &tauri::AppHandle<R>, _handler: super::Handler) {}
    pub fn update<R: tauri::Runtime>(_app: &tauri::AppHandle<R>, _info: super::MediaInfo) {}
}

/// Sent to the UI when a media key or a system control asks for playback to change.
pub const COMMAND_EVENT: &str = "media://command";

/// What the system controls show. All text is in the UI language.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    /// Station name, or None before anything was picked (the controls then show nothing).
    pub station: Option<String>,
    /// The song title from the stream, when it sends one.
    pub song: Option<String>,
    /// What to show under the station when there is no song: "Connecting…", "Live", ...
    pub status: Option<String>,
    /// The station's logo (http or https), for the controls that show artwork.
    pub art_url: Option<String>,
    pub playback: Playback,
}

impl MediaInfo {
    /// The two lines the controls show: the song over the station while a title is known, else
    /// the station over its state.
    pub fn lines(&self) -> (Option<&str>, Option<&str>) {
        let station = non_empty(self.station.as_deref());
        match non_empty(self.song.as_deref()) {
            Some(song) if station.is_some() => (Some(song), station),
            _ => (station, station.and(non_empty(self.status.as_deref()))),
        }
    }

    /// The artwork URL, if it is one the system can load. Not used on macOS, which would need the
    /// image itself.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub fn art_url(&self) -> Option<&str> {
        non_empty(self.art_url.as_deref()).filter(|u| u.starts_with("https://") || u.starts_with("http://"))
    }
}

fn non_empty(s: Option<&str>) -> Option<&str> {
    s.map(str::trim).filter(|s| !s.is_empty())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Playback {
    /// Nothing picked yet.
    #[default]
    Stopped,
    /// A station is picked but not playing: Play starts it.
    Paused,
    /// Playing, connecting or reconnecting: Pause stops it.
    Playing,
}

/// What a media key or system control asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Command {
    Play,
    Pause,
    /// Windows has no play/pause button of its own (its media key arrives as Play or Pause).
    #[cfg_attr(target_os = "windows", allow(dead_code))]
    Toggle,
    Stop,
}

/// Requests from the platform's controls, called from any thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub enum Action {
    Playback(Command),
    /// Bring the window to the front (MPRIS Raise).
    Raise,
    /// Quit the app (MPRIS Quit).
    Quit,
}

pub type Handler = Arc<dyn Fn(Action) + Send + Sync + 'static>;

/// Managed state: the last info sent, so unchanged updates (the UI sends one per player change)
/// don't reach the system at all.
#[derive(Default)]
pub struct MediaControlsState {
    last: Mutex<Option<MediaInfo>>,
}

/// Registers with the system. Call once, on the main thread, after the main window exists
/// (Windows ties its controls to the window). Failures are logged: the app works without them.
pub fn start<R: Runtime>(app: &AppHandle<R>) {
    app.manage(MediaControlsState::default());
    let handle = app.clone();
    let handler: Handler = Arc::new(move |action| match action {
        Action::Playback(command) => {
            if let Err(e) = handle.emit(COMMAND_EVENT, command) {
                log::warn!("can't send a media key to the UI: {e}");
            }
        }
        Action::Raise => crate::tray::show_window(&handle),
        Action::Quit => handle.exit(0),
    });
    platform::start(app, handler);
}

/// Called by the UI whenever the station, song, state or language changes.
pub fn set_info<R: Runtime>(app: &AppHandle<R>, info: MediaInfo) {
    let Some(state) = app.try_state::<MediaControlsState>() else { return };
    {
        let Ok(mut last) = state.last.lock() else { return };
        if last.as_ref() == Some(&info) {
            return;
        }
        *last = Some(info.clone());
    }
    platform::update(app, info);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(station: Option<&str>, song: Option<&str>, status: Option<&str>) -> MediaInfo {
        MediaInfo {
            station: station.map(Into::into),
            song: song.map(Into::into),
            status: status.map(Into::into),
            ..Default::default()
        }
    }

    #[test]
    fn song_over_station_else_station_over_state() {
        assert_eq!(info(Some("Radio X"), Some("Song"), Some("Live")).lines(), (Some("Song"), Some("Radio X")));
        assert_eq!(info(Some("Radio X"), None, Some("Live")).lines(), (Some("Radio X"), Some("Live")));
        assert_eq!(info(Some("Radio X"), Some("  "), None).lines(), (Some("Radio X"), None));
        assert_eq!(info(None, Some("Song"), Some("Live")).lines(), (None, None));
    }

    #[test]
    fn only_web_artwork() {
        let mut i = MediaInfo { art_url: Some("https://example.org/logo.png".into()), ..Default::default() };
        assert_eq!(i.art_url(), Some("https://example.org/logo.png"));
        i.art_url = Some("file:///etc/passwd".into());
        assert_eq!(i.art_url(), None);
    }

    #[test]
    fn wire_format() {
        let i: MediaInfo = serde_json::from_str(
            r#"{"station":"Radio X","song":null,"status":"Live","artUrl":null,"playback":"playing"}"#,
        )
        .unwrap();
        assert_eq!(i.playback, Playback::Playing);
        assert_eq!(serde_json::to_string(&Command::Toggle).unwrap(), r#""toggle""#);
    }
}
