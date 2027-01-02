//! Playback engine. See `CLAUDE.md` for the pipeline overview.
//!
//! Threads:
//! - **control thread** (`audio-control`): owns the cpal output stream (not `Send` on all
//!   platforms), handles play/stop commands from the UI, runs the sleep timer and frees retired
//!   sources.
//! - **decoder thread** (`audio-decoder`), one per station start: network, decoding and
//!   resampling. Stopped through a cancel flag (set when the mixer retires its source),
//!   never joined, so a slow network read can't block the UI.
//! - **cpal callback**: mixer (normalization gain, crossfade between stations), EQ, volume,
//!   limiter, device output.

pub mod check;
pub mod decode;
pub mod eq;
pub mod hls;
pub mod limiter;
pub mod loudness;
pub mod mixer;
pub mod output;
pub mod resample;
pub mod sleep;
pub mod source;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;

use eq::EqSettings;
use loudness::{Leveler, LoudnessMemory, StationGain};
use mixer::{MixerMsg, Source};
use output::{BUFFER_SECS, SharedControls};
use sleep::SleepTimer;

pub const USER_AGENT: &str = concat!("AirglowFM/", env!("AIRGLOW_VERSION"));

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayerState {
    Connecting,
    /// The stream dropped after playing; trying again.
    Reconnecting,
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
    /// Sent when the sleep timer is set, whenever its minutes change and when the music starts to
    /// fade out; 0 minutes means it has just stopped the radio.
    #[serde(rename_all = "camelCase")]
    SleepTimer { minutes_left: u32, fading: bool },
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
    Play {
        station_id: String,
        url: String,
    },
    Stop,
    /// Sets the sleep timer, replacing a running one, or turns it off.
    SleepTimer(Option<Duration>),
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

    /// Stops the radio after this long, with a slow fade-out; `None` turns the timer off. Stopping
    /// by hand turns it off too, switching stations doesn't.
    pub fn set_sleep_timer(&self, after: Option<Duration>) {
        let _ = self.commands.send(Command::SleepTimer(after));
    }

    pub fn set_volume(&self, volume: f32) {
        self.controls.set_volume(volume);
    }

    pub fn set_muted(&self, muted: bool) {
        self.controls.set_muted(muted);
    }

    pub fn set_normalize(&self, on: bool) {
        self.controls.set_normalize(on);
    }

    pub fn set_eq(&self, settings: EqSettings) {
        self.controls.set_eq(settings);
    }

    pub fn is_buffering(&self) -> bool {
        self.controls.is_buffering()
    }
}

/// The open output stream. Kept for the app's lifetime; reopened if the device fails.
struct Output {
    _stream: cpal::Stream,
    format: output::DeviceFormat,
    link: output::MixerLink,
    broken: Arc<AtomicBool>,
}

fn open_output(controls: &Arc<SharedControls>) -> Result<Output, String> {
    let broken = Arc::new(AtomicBool::new(false));
    let flag = broken.clone();
    let (stream, format, link) = output::open_default_output(controls.clone(), move |e| {
        log::warn!("audio output error: {e}");
        if output::needs_reopen(e.kind()) {
            // Device unplugged, or the system slept: the control thread opens a fresh stream.
            flag.store(true, Ordering::Relaxed);
        }
    })?;
    Ok(Output { _stream: stream, format, link, broken })
}

/// The station the user last started and hasn't stopped.
struct Active {
    station_id: String,
    url: String,
    cancel: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
}

/// A control-loop tick (normally 250 ms) that took this long in wall-clock time means the system
/// was asleep: the connection and often the audio device are stale, so the station restarts.
const WAKE_GAP: Duration = Duration::from_secs(8);

/// HTTP client for stations. Create and drop it outside async code (it is a blocking client).
fn http_client() -> reqwest::Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(10))
        // Per read, not total: a live stream never "finishes". Short enough that a dead
        // connection (Wi-Fi dropped) is noticed soon after the buffer runs out.
        .timeout(Duration::from_secs(12))
        .build()
}

fn control_loop(rx: Receiver<Command>, controls: Arc<SharedControls>, events: EventSink) {
    let client = match http_client() {
        Ok(c) => c,
        Err(e) => {
            log::error!("can't create HTTP client: {e}");
            return;
        }
    };
    let loudness = LoudnessMemory::default();
    let mut output: Option<Output> = None;
    let mut active: Option<Active> = None;
    let mut sleep: Option<SleepTimer> = None;
    let mut last_tick = SystemTime::now();

    loop {
        // Wake up regularly to free sources the mixer has retired.
        let cmd = match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(cmd) => Some(cmd),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let now = SystemTime::now();
        let woke = now.duration_since(last_tick).is_ok_and(|gap| gap >= WAKE_GAP);
        last_tick = now;
        if let Some(out) = output.as_mut() {
            while out.link.graveyard.pop().is_ok() {}
        }
        let broken = output.as_ref().is_some_and(|o| o.broken.load(Ordering::Relaxed));
        // Ask before closing a broken output: closing it frees the station's buffer, which ends its
        // decoder within milliseconds, and the station would look as if it had given up by itself.
        let running = active.as_ref().is_some_and(|a| !a.finished.load(Ordering::Relaxed));
        if broken {
            output = None;
        }
        // Before the restart below, so a timer that ran out while the system slept wins over it.
        if let Some(timer) = sleep.as_mut() {
            let remaining = timer.remaining(Instant::now(), now);
            controls.set_sleep_fade(sleep::fade_level(remaining));
            let report = timer.report(remaining);
            if remaining.is_zero() {
                sleep = None;
                stop(&mut output, &mut active, &events);
            }
            if let Some((minutes_left, fading)) = report {
                events.emit(PlayerEvent::SleepTimer { minutes_left, fading });
            }
        }
        // Resume a station that is still meant to be playing after sleep or a device error, unless
        // the user just stopped it or picked another.
        let restart = (woke || broken) && running && !matches!(cmd, Some(Command::Play { .. } | Command::Stop));
        match cmd {
            Some(Command::Stop) => {
                // The fade level stays where it is, so the music doesn't swell while it stops.
                sleep = None;
                stop(&mut output, &mut active, &events);
            }
            Some(Command::SleepTimer(after)) => {
                sleep = after.map(|length| SleepTimer::new(length, Instant::now(), now));
                if sleep.is_none() && active.is_some() {
                    controls.set_sleep_fade(1.0);
                }
            }
            Some(Command::Play { station_id, url }) => {
                if sleep.is_none() {
                    controls.set_sleep_fade(1.0);
                }
                events.emit(PlayerEvent::state(&station_id, PlayerState::Connecting));
                // On failure the previous station (if any) keeps its slot; the mixer still owns it.
                if let Some(a) = start(&mut output, &controls, &client, &events, &loudness, station_id, url, false) {
                    active = Some(a);
                }
            }
            None => {}
        }
        if restart && let Some(a) = active.take() {
            log::info!("restarting {} ({})", a.station_id, if woke { "system woke" } else { "device error" });
            a.cancel.store(true, Ordering::Relaxed);
            events.emit(PlayerEvent::state(&a.station_id, PlayerState::Reconnecting));
            active = start(&mut output, &controls, &client, &events, &loudness, a.station_id, a.url, true);
        }
    }
}

/// Fades the radio out and stops its decoder.
fn stop(output: &mut Option<Output>, active: &mut Option<Active>, events: &EventSink) {
    if let Some(out) = output.as_mut() {
        let _ = out.link.inbox.push(MixerMsg::Stop);
    }
    if let Some(a) = active.take() {
        a.cancel.store(true, Ordering::Relaxed);
        events.emit(PlayerEvent::state(&a.station_id, PlayerState::Stopped));
    }
}

/// Opens the output if needed and starts a decoder for the station. Reports failures to the UI.
#[allow(clippy::too_many_arguments)]
fn start(
    output: &mut Option<Output>,
    controls: &Arc<SharedControls>,
    client: &reqwest::blocking::Client,
    events: &EventSink,
    loudness: &LoudnessMemory,
    station_id: String,
    url: String,
    resume: bool,
) -> Option<Active> {
    if output.is_none() {
        match open_output(controls) {
            Ok(o) => *output = Some(o),
            Err(e) => {
                events.emit(PlayerEvent::error(&station_id, e));
                return None;
            }
        }
    }
    let out = output.as_mut()?;

    let capacity = (out.format.sample_rate as f32 * BUFFER_SECS) as usize * 2;
    let (producer, consumer) = rtrb::RingBuffer::new(capacity);
    let cancel = Arc::new(AtomicBool::new(false));
    let finished = Arc::new(AtomicBool::new(false));
    let gain = StationGain::default();
    let session = decode::Session {
        station_id: station_id.clone(),
        url: url.clone(),
        device_rate: out.format.sample_rate,
        producer,
        cancel: cancel.clone(),
        finished: finished.clone(),
        leveler: Leveler::new(out.format.sample_rate, &station_id, loudness.clone(), gain.clone()),
        resume,
        client: client.clone(),
        events: events.clone(),
    };
    if let Err(e) = thread::Builder::new().name("audio-decoder".into()).spawn(move || decode::run(session)) {
        events.emit(PlayerEvent::error(&station_id, format!("Can't start decoding: {e}")));
        return None;
    }
    // The mixer keeps the previous station playing until this one is buffered, then crossfades.
    if out.link.inbox.push(MixerMsg::Play(Source::new(consumer, cancel.clone(), gain))).is_err() {
        cancel.store(true, Ordering::Relaxed);
        events.emit(PlayerEvent::error(&station_id, "Audio output is not responding".into()));
        return None;
    }
    Some(Active { station_id, url, cancel, finished })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleep_timer_reports_its_minutes_then_its_end_and_a_stop_cancels_it() {
        let (tx, rx) = mpsc::channel();
        let events = EventSink::new(move |e| {
            if let PlayerEvent::SleepTimer { minutes_left, .. } = e {
                let _ = tx.send(minutes_left);
            }
        });
        let player = Player::new(events, 0.5, EqSettings::default());
        let next = || rx.recv_timeout(Duration::from_secs(5)).ok();

        player.set_sleep_timer(Some(Duration::from_millis(400)));
        assert_eq!((next(), next()), (Some(1), Some(0)));
        assert!(player.controls.sleep_fade() < 0.001, "stays faded out until the next play");

        player.set_sleep_timer(Some(Duration::from_millis(600)));
        assert_eq!(next(), Some(1));
        player.stop();
        assert!(rx.recv_timeout(Duration::from_secs(1)).is_err(), "cancelled");
    }
}
