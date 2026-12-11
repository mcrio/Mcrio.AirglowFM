//! Linux: an MPRIS player on the session bus (org.mpris.MediaPlayer2), which KDE, GNOME and other
//! desktops show in their panel and lock screen and drive with the media keys.
//!
//! One `media-controls` thread owns the D-Bus connection and applies the updates in order. Inside
//! Flatpak the name is `org.mpris.MediaPlayer2.<app id>`, which the sandbox may own without any
//! extra permission.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver, Sender};

use tauri::{AppHandle, Runtime};
use zbus::interface;
use zbus::zvariant::{ObjectPath, Value};

use super::{Action, Command, Handler, MediaInfo, Playback};

const PATH: &str = "/org/mpris/MediaPlayer2";
/// Bus name suffix and desktop file outside Flatpak (the binary name, as in the .deb).
const NAME: &str = "airglow_fm";
const DESKTOP_ENTRY: &str = "airglow-fm";

static UPDATES: OnceLock<Sender<MediaInfo>> = OnceLock::new();

pub fn start<R: Runtime>(_app: &AppHandle<R>, handler: Handler) {
    let (tx, rx) = mpsc::channel();
    if UPDATES.set(tx).is_err() {
        return;
    }
    let spawned = std::thread::Builder::new().name("media-controls".into()).spawn(move || {
        if let Err(e) = serve(handler, rx) {
            log::warn!("media controls (MPRIS) unavailable: {e}");
        }
    });
    if let Err(e) = spawned {
        log::warn!("can't start the media controls thread: {e}");
    }
}

pub fn update<R: Runtime>(_app: &AppHandle<R>, info: MediaInfo) {
    if let Some(tx) = UPDATES.get() {
        let _ = tx.send(info);
    }
}

fn serve(handler: Handler, updates: Receiver<MediaInfo>) -> zbus::Result<()> {
    let flatpak_id = std::env::var("FLATPAK_ID").ok().filter(|id| !id.is_empty());
    let name = format!("org.mpris.MediaPlayer2.{}", flatpak_id.as_deref().unwrap_or(NAME));
    let root = Root { handler: handler.clone(), desktop_entry: flatpak_id.unwrap_or_else(|| DESKTOP_ENTRY.into()) };
    let player = Player { handler, info: MediaInfo::default(), track: 0 };
    let connection = zbus::blocking::connection::Builder::session()?
        .serve_at(PATH, root)?
        .serve_at(PATH, player)?
        .name(name)?
        .build()?;
    let player = connection.object_server().interface::<_, Player>(PATH)?;
    // Ends when the app exits (the sender lives in a static, so in practice never).
    for info in updates {
        let (status_changed, metadata_changed) = player.get_mut().set(info);
        let emitter = player.signal_emitter();
        let player = player.get();
        // A failed signal only leaves a panel out of date until the next change.
        let sent = zbus::block_on(async {
            if status_changed {
                player.playback_status_changed(emitter).await?;
                player.can_play_changed(emitter).await?;
                player.can_pause_changed(emitter).await?;
            }
            if metadata_changed {
                player.metadata_changed(emitter).await?;
            }
            zbus::Result::Ok(())
        });
        if let Err(e) = sent {
            log::warn!("can't update the media controls: {e}");
        }
    }
    Ok(())
}

/// org.mpris.MediaPlayer2: the application.
struct Root {
    handler: Handler,
    desktop_entry: String,
}

#[interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {
        (self.handler)(Action::Raise);
    }

    fn quit(&self) {
        (self.handler)(Action::Quit);
    }

    #[zbus(property)]
    fn can_quit(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn identity(&self) -> &str {
        "Airglow FM"
    }

    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        &self.desktop_entry
    }

    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

/// org.mpris.MediaPlayer2.Player: a live stream, so no seeking and no next or previous track.
struct Player {
    handler: Handler,
    info: MediaInfo,
    /// Bumped whenever the shown song or station changes, so clients see a new track.
    track: u64,
}

impl Player {
    /// Stores the new info; returns whether the playback status and the metadata changed.
    fn set(&mut self, info: MediaInfo) -> (bool, bool) {
        let status_changed = info.playback != self.info.playback;
        let metadata_changed = info.lines() != self.info.lines() || info.art_url() != self.info.art_url();
        if info.lines().0 != self.info.lines().0 {
            self.track += 1;
        }
        self.info = info;
        (status_changed, metadata_changed)
    }

    fn command(&self, command: Command) {
        if self.info.station.is_some() {
            (self.handler)(Action::Playback(command));
        }
    }
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn play(&self) {
        self.command(Command::Play);
    }

    fn pause(&self) {
        self.command(Command::Pause);
    }

    fn play_pause(&self) {
        self.command(Command::Toggle);
    }

    fn stop(&self) {
        self.command(Command::Stop);
    }

    // Required by the interface; CanGoNext, CanGoPrevious and CanSeek say they do nothing.
    fn next(&self) {}
    fn previous(&self) {}
    fn seek(&self, _offset: i64) {}
    fn set_position(&self, _track_id: ObjectPath<'_>, _position: i64) {}
    fn open_uri(&self, _uri: String) {}

    #[zbus(property)]
    fn playback_status(&self) -> &str {
        match self.info.playback {
            Playback::Playing => "Playing",
            Playback::Paused => "Paused",
            Playback::Stopped => "Stopped",
        }
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<&str, Value<'_>> {
        let mut map = HashMap::new();
        let (title, subtitle) = self.info.lines();
        let track = match title {
            Some(_) => format!("/rs/trimedia/airglow_fm/track/{}", self.track),
            None => "/org/mpris/MediaPlayer2/TrackList/NoTrack".into(),
        };
        if let Ok(path) = ObjectPath::try_from(track) {
            map.insert("mpris:trackid", Value::from(path));
        }
        if let Some(title) = title {
            map.insert("xesam:title", Value::from(title));
        }
        if let Some(subtitle) = subtitle {
            map.insert("xesam:artist", Value::from(vec![subtitle]));
        }
        if let Some(url) = self.info.art_url() {
            map.insert("mpris:artUrl", Value::from(url));
        }
        map
    }

    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn position(&self) -> i64 {
        0
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        self.info.station.is_some()
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        self.info.station.is_some()
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
}
