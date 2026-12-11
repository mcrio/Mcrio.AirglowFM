//! Playback engine. See `CLAUDE.md` for the pipeline overview.
//!
//! Threads:
//! - **control thread** (`audio-control`): owns the cpal output stream (not `Send` on all
//!   platforms) and handles play/stop commands from the UI.
//! - **decoder thread** (`audio-decoder`), one per station start: network, decoding and
//!   resampling. Stopped through a cancel flag, never joined, so a slow network read can't
//!   block the UI.
//! - **cpal callback**: EQ, volume, device output.

pub mod decode;
pub mod eq;
pub mod output;
pub mod resample;
pub mod source;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use serde::Serialize;

use eq::EqSettings;
use output::{BUFFER_SECS, SharedControls};

pub const USER_AGENT: &str = concat!("AirglowFM/", env!("CARGO_PKG_VERSION"));

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayerState {
    Connecting,
    Playing,
    Stopped,
    Error,
}

/// Sent to the UI as the `player://event` Tauri event.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PlayerEvent {
    #[serde(rename_all = "camelCase")]
    State {
        station_id: String,
        state: PlayerState,
        codec: Option<String>,
        bitrate_kbps: Option<u32>,
        message: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Title { station_id: String, title: String },
}

impl PlayerEvent {
    fn state(station_id: &str, state: PlayerState) -> Self {
        Self::State { station_id: station_id.into(), state, codec: None, bitrate_kbps: None, message: None }
    }
    fn playing(station_id: &str, codec: String, bitrate_kbps: Option<u32>) -> Self {
        Self::State {
            station_id: station_id.into(),
            state: PlayerState::Playing,
            codec: Some(codec),
            bitrate_kbps,
            message: None,
        }
    }
    fn error(station_id: &str, message: String) -> Self {
        Self::State {
            station_id: station_id.into(),
            state: PlayerState::Error,
            codec: None,
            bitrate_kbps: None,
            message: Some(message),
        }
    }
    fn title(station_id: &str, title: String) -> Self {
        Self::Title { station_id: station_id.into(), title }
    }
}

/// Where player events go. In the app this emits a Tauri event; in tests it can collect them.
#[derive(Clone)]
pub struct EventSink(Arc<dyn Fn(PlayerEvent) + Send + Sync>);

impl EventSink {
    pub fn new(f: impl Fn(PlayerEvent) + Send + Sync + 'static) -> Self {
        Self(Arc::new(f))
    }
    pub fn emit(&self, event: PlayerEvent) {
        (self.0)(event)
    }
}

enum Command {
    Play { station_id: String, url: String },
    Stop,
}

/// Handle used by Tauri commands. Cheap to share; all methods return immediately.
pub struct Player {
    commands: Sender<Command>,
    controls: Arc<SharedControls>,
}

impl Player {
    pub fn new(events: EventSink, volume: f32, eq: EqSettings) -> Self {
        let controls = Arc::new(SharedControls::new(volume, eq));
        let (tx, rx) = mpsc::channel();
        let thread_controls = controls.clone();
        thread::Builder::new()
            .name("audio-control".into())
            .spawn(move || control_loop(rx, thread_controls, events))
            .expect("failed to start audio thread");
        Self { commands: tx, controls }
    }

    pub fn play(&self, station_id: String, url: String) {
        let _ = self.commands.send(Command::Play { station_id, url });
    }

    pub fn stop(&self) {
        let _ = self.commands.send(Command::Stop);
    }

    pub fn set_volume(&self, volume: f32) {
        self.controls.set_volume(volume);
    }

    pub fn set_muted(&self, muted: bool) {
        self.controls.set_muted(muted);
    }

    pub fn set_eq(&self, settings: EqSettings) {
        self.controls.set_eq(settings);
    }

    pub fn is_buffering(&self) -> bool {
        self.controls.is_buffering()
    }
}

struct Active {
    station_id: String,
    cancel: Arc<AtomicBool>,
    // Dropping the stream stops output.
    _stream: cpal::Stream,
}

fn control_loop(rx: Receiver<Command>, controls: Arc<SharedControls>, events: EventSink) {
    let client = match reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(10))
        // Per read, not total: a live stream never "finishes".
        .timeout(Duration::from_secs(20))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            log::error!("can't create HTTP client: {e}");
            return;
        }
    };
    let mut active: Option<Active> = None;

    while let Ok(cmd) = rx.recv() {
        if let Some(prev) = active.take() {
            prev.cancel.store(true, Ordering::Relaxed);
            if matches!(cmd, Command::Stop) {
                events.emit(PlayerEvent::state(&prev.station_id, PlayerState::Stopped));
            }
        }
        let Command::Play { station_id, url } = cmd else { continue };

        events.emit(PlayerEvent::state(&station_id, PlayerState::Connecting));
        let cancel = Arc::new(AtomicBool::new(false));
        let mut producer = None;
        let error_events = events.clone();
        let error_station = station_id.clone();
        let opened = output::open_default_output(
            controls.clone(),
            |format| {
                let capacity = (format.sample_rate as f32 * BUFFER_SECS) as usize * 2;
                let (p, c) = rtrb::RingBuffer::new(capacity);
                producer = Some(p);
                c
            },
            move |e| {
                log::warn!("audio output error: {e}");
                error_events.emit(PlayerEvent::error(&error_station, format!("Audio output error: {e}")));
            },
        );
        let (stream, format) = match opened {
            Ok(v) => v,
            Err(e) => {
                events.emit(PlayerEvent::error(&station_id, e));
                continue;
            }
        };
        let Some(producer) = producer else { continue };

        let session = decode::Session {
            station_id: station_id.clone(),
            url,
            device_rate: format.sample_rate,
            producer,
            cancel: cancel.clone(),
            client: client.clone(),
            events: events.clone(),
        };
        if let Err(e) = thread::Builder::new().name("audio-decoder".into()).spawn(move || decode::run(session)) {
            events.emit(PlayerEvent::error(&station_id, format!("Can't start decoding: {e}")));
            continue;
        }
        active = Some(Active { station_id, cancel, _stream: stream });
    }
}
