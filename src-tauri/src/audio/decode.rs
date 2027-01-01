//! The decoder thread: HTTP stream → Symphonia → stereo f32 → resampler → loudness measurement → ring buffer.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use rtrb::Producer;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::{MediaSourceStream, ReadOnlySource};
use symphonia::core::meta::MetadataOptions;

use super::loudness::Leveler;
use super::resample::StereoResampler;
use super::source::{self, StreamInfo};
use super::{EventSink, PlayerEvent, PlayerState};

/// Retries before giving up on a station that hasn't played yet (a broken station should fail fast).
const MAX_FIRST_RETRIES: u32 = 4;
/// Once a station has played, how long to keep trying after the stream drops. Long enough for a
/// Wi-Fi reconnect, a router restart or the network coming back after sleep.
const RECONNECT_WINDOW: Duration = Duration::from_secs(120);
/// A connection that played at least this long counts as recovered: the next drop starts afresh.
const STABLE_AFTER: Duration = Duration::from_secs(15);
/// Longest wait between attempts.
const MAX_BACKOFF: Duration = Duration::from_secs(10);

/// Wait before retry number `attempt` (1-based): 1, 2, 4, 8, then 10 s.
fn backoff(attempt: u32) -> Duration {
    Duration::from_secs(1 << (attempt.max(1) - 1).min(4)).min(MAX_BACKOFF)
}

/// Codecs we decode. Symphonia's own AAC decoder is left out on purpose: it can't do HE-AAC,
/// so FDK AAC handles all AAC. Symphonia's ADTS/MP4 demuxers are still used.
fn codecs() -> &'static CodecRegistry {
    static REGISTRY: OnceLock<CodecRegistry> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        use symphonia::default::codecs::{AdpcmDecoder, FlacDecoder, MpaDecoder, PcmDecoder, VorbisDecoder};
        let mut registry = CodecRegistry::new();
        registry.register_audio_decoder::<MpaDecoder>();
        registry.register_audio_decoder::<symphonia_adapter_fdk_aac::AacDecoder>();
        registry.register_audio_decoder::<VorbisDecoder>();
        registry.register_audio_decoder::<FlacDecoder>();
        registry.register_audio_decoder::<PcmDecoder>();
        registry.register_audio_decoder::<AdpcmDecoder>();
        registry
    })
}

pub struct Session {
    pub station_id: String,
    pub url: String,
    pub device_rate: u32,
    pub producer: Producer<f32>,
    pub cancel: Arc<AtomicBool>,
    /// Set when `run` returns, whether cancelled or given up.
    pub finished: Arc<AtomicBool>,
    /// Measures the station for volume normalization (also while that is off, so switching it on
    /// works at once). Kept across reconnects.
    pub leveler: Leveler,
    /// Start in the "reconnecting" state (the control thread is restarting a station that was
    /// already playing, e.g. after sleep), so the retry window applies from the start.
    pub resume: bool,
    pub client: Client,
    pub events: EventSink,
}

enum Outcome {
    Cancelled,
    /// The server closed the stream; reconnect.
    Ended,
}

/// Runs until cancelled, or until the station keeps failing: 4 retries before it has ever
/// played, then up to `RECONNECT_WINDOW` after each drop.
pub fn run(mut s: Session) {
    run_inner(&mut s);
    s.finished.store(true, Ordering::Relaxed);
}

fn run_inner(s: &mut Session) {
    let mut played = s.resume;
    let mut failures = 0;
    // When the current run of failures began.
    let mut dropped_at: Option<Instant> = None;
    loop {
        if s.cancel.load(Ordering::Relaxed) {
            return;
        }
        let state = if played { PlayerState::Reconnecting } else { PlayerState::Connecting };
        s.events.emit(PlayerEvent::state(&s.station_id, state));
        let started = Instant::now();
        let result = play_once(s, &mut played);
        if started.elapsed() >= STABLE_AFTER {
            failures = 0;
            dropped_at = None;
        }
        let reason = match result {
            Ok(Outcome::Cancelled) => return,
            Ok(Outcome::Ended) => "The station ended the stream".to_string(),
            Err(e) => e,
        };
        if s.cancel.load(Ordering::Relaxed) {
            return;
        }
        failures += 1;
        let dropped_at = *dropped_at.get_or_insert_with(Instant::now);
        let give_up = if played {
            dropped_at.elapsed() + backoff(failures) > RECONNECT_WINDOW
        } else {
            failures > MAX_FIRST_RETRIES
        };
        log::warn!("stream {} failed (attempt {failures}): {reason}", s.station_id);
        if give_up {
            let message = if played { "Lost the connection to the station".to_string() } else { reason };
            s.events.emit(PlayerEvent::error(&s.station_id, message));
            return;
        }
        if played {
            s.events.emit(PlayerEvent::state(&s.station_id, PlayerState::Reconnecting));
        }
        let until = Instant::now() + backoff(failures);
        while Instant::now() < until {
            if s.cancel.load(Ordering::Relaxed) || s.producer.is_abandoned() {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}

/// A connected stream with its decoder set up.
pub(super) struct OpenStream {
    pub format: Box<dyn FormatReader>,
    pub track_id: u32,
    pub decoder: Box<dyn AudioDecoder>,
    pub codec_name: String,
    pub info: StreamInfo,
}

/// Connects and finds the audio track. See `source::open_stream` for `deadline` and `on_title`.
pub(super) fn open(
    client: &Client,
    url: &str,
    deadline: Option<Instant>,
    on_title: impl Fn(String) + Send + Sync + 'static,
) -> Result<OpenStream, String> {
    let (reader, info) = source::open_stream(client, url, deadline, on_title)?;

    let mut hint = Hint::new();
    if let Some(ext) = source::hint_extension(info.content_type.as_deref()) {
        hint.with_extension(ext);
    }
    let mss = MediaSourceStream::new(Box::new(ReadOnlySource::new(reader)), Default::default());
    let format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| match info.content_type.as_deref() {
            Some("text/html" | "application/xhtml+xml") => "This link opens a web page, not a stream".to_string(),
            _ => format!("Unrecognised stream format: {e}"),
        })?;

    let track = format.default_track(TrackType::Audio).ok_or("The stream has no audio")?;
    let track_id = track.id;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("The stream's audio format is missing")?;
    let decoder = codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|e| format!("Unsupported audio codec: {e}"))?;
    let codec_name = codec_label(&info, decoder.codec_info().short_name);
    Ok(OpenStream { format, track_id, decoder, codec_name, info })
}

fn play_once(s: &mut Session, played: &mut bool) -> Result<Outcome, String> {
    let events = s.events.clone();
    let station_id = s.station_id.clone();
    let OpenStream { mut format, track_id, mut decoder, codec_name, info } =
        open(&s.client, &s.url, None, move |title| {
            events.emit(PlayerEvent::title(&station_id, title));
        })?;

    let mut interleaved: Vec<f32> = Vec::new();
    let mut stereo: Vec<f32> = Vec::new();
    let mut resampled: Vec<f32> = Vec::new();
    let mut resampler: Option<StereoResampler> = None;
    let mut announced = false;
    let mut decode_errors = 0;

    loop {
        if s.cancel.load(Ordering::Relaxed) {
            return Ok(Outcome::Cancelled);
        }
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => return Ok(Outcome::Ended),
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                return Ok(Outcome::Ended);
            }
            Err(e) => return Err(format!("Stream error: {e}")),
        };
        if packet.track_id != track_id {
            continue;
        }
        let buf = match decoder.decode(&packet) {
            Ok(buf) => buf,
            Err(SymError::DecodeError(e)) => {
                // Radio streams often start mid-frame; skip a few bad packets.
                decode_errors += 1;
                if decode_errors > 50 {
                    return Err(format!("Can't decode the stream: {e}"));
                }
                continue;
            }
            Err(e) => return Err(format!("Can't decode the stream: {e}")),
        };
        decode_errors = 0;
        if buf.frames() == 0 {
            continue;
        }
        let rate = buf.spec().rate();
        let channels = buf.spec().channels().count().max(1);

        interleaved.resize(buf.samples_interleaved(), 0.0);
        buf.copy_to_slice_interleaved(&mut interleaved);
        to_stereo(&interleaved, channels, &mut stereo);

        // HE-AAC can report its real (doubled) rate only after the first frames, so the
        // resampler follows the decoded buffers rather than the stream headers.
        if resampler.as_ref().map(StereoResampler::input_rate) != Some(rate) {
            resampler = Some(StereoResampler::new(rate, s.device_rate)?);
        }
        resampled.clear();
        if let Some(r) = resampler.as_mut() {
            r.process(&stereo, &mut resampled)?;
        }

        s.leveler.process(&resampled);
        if !push_all(&mut s.producer, &resampled, &s.cancel) {
            return Ok(Outcome::Cancelled);
        }
        if !announced {
            announced = true;
            *played = true;
            s.events.emit(PlayerEvent::playing(&s.station_id, codec_name.clone(), info.bitrate_kbps));
        }
    }
}

/// Down/up-mixes interleaved audio to interleaved stereo.
fn to_stereo(input: &[f32], channels: usize, out: &mut Vec<f32>) {
    out.clear();
    match channels {
        1 => out.extend(input.iter().flat_map(|&s| [s, s])),
        2 => out.extend_from_slice(input),
        n => out.extend(input.chunks_exact(n).flat_map(|f| [f[0], f[1]])),
    }
}

/// Blocks until all samples are in the ring buffer. Returns false if cancelled meanwhile.
fn push_all(producer: &mut Producer<f32>, mut samples: &[f32], cancel: &AtomicBool) -> bool {
    while !samples.is_empty() {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        if producer.is_abandoned() {
            return false;
        }
        let (_, rest) = producer.push_partial_slice(samples);
        samples = rest;
        if !samples.is_empty() {
            thread::sleep(Duration::from_millis(10));
        }
    }
    true
}

fn codec_label(info: &StreamInfo, short_name: &str) -> String {
    match short_name {
        "aac" if matches!(info.content_type.as_deref(), Some("audio/aacp" | "audio/x-aacp")) => "AAC+".into(),
        "mp3" | "mpa" => "MP3".into(),
        other => other.to_ascii_uppercase(),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn mono_is_duplicated() {
        let mut out = Vec::new();
        to_stereo(&[0.1, 0.2], 1, &mut out);
        assert_eq!(out, vec![0.1, 0.1, 0.2, 0.2]);
    }

    #[test]
    fn surround_keeps_front_pair() {
        let mut out = Vec::new();
        to_stereo(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], 3, &mut out);
        assert_eq!(out, vec![1.0, 2.0, 4.0, 5.0]);
    }

    /// Serves `body` over HTTP like an Icecast server: ICY metadata every `METAINT` bytes,
    /// with a song title in the first block.
    pub fn serve_icy(body: Vec<u8>, content_type: &'static str, title: &'static str) -> String {
        use std::io::{BufRead, BufReader, Write};
        const METAINT: usize = 4096;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            for conn in listener.incoming() {
                let Ok(mut conn) = conn else { return };
                let mut reader = BufReader::new(conn.try_clone().unwrap());
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                    line.clear();
                }
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nicy-metaint: {METAINT}\r\nicy-name: Test FM\r\nicy-br: 32\r\nConnection: close\r\n\r\n"
                );
                let mut out = head.into_bytes();
                for (i, chunk) in body.chunks(METAINT).enumerate() {
                    out.extend_from_slice(chunk);
                    if chunk.len() == METAINT {
                        if i == 0 {
                            let mut meta = format!("StreamTitle='{title}';").into_bytes();
                            meta.resize(meta.len().div_ceil(16) * 16, 0);
                            out.push((meta.len() / 16) as u8);
                            out.extend_from_slice(&meta);
                        } else {
                            out.push(0);
                        }
                    }
                }
                let _ = conn.write_all(&out);
            }
        });
        format!("http://{addr}/stream")
    }

    /// Runs the real pipeline against a local server and checks we get events and audio.
    fn assert_plays(fixture: &str, content_type: &'static str, expected_codec: &str) {
        let body = std::fs::read(format!("{}/tests/fixtures/{fixture}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let url = serve_icy(body, content_type, "Artist - Song");
        let device_rate = 48_000;
        let (producer, mut consumer) = rtrb::RingBuffer::new(device_rate * 2 * 10);
        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink_events = events.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let session = Session {
            station_id: "test".into(),
            url,
            device_rate: device_rate as u32,
            producer,
            cancel: cancel.clone(),
            finished: Arc::new(AtomicBool::new(false)),
            leveler: Leveler::new(48_000, "test", Default::default(), Default::default()),
            resume: false,
            client: Client::builder().no_proxy().build().unwrap(),
            events: EventSink::new(move |e| sink_events.lock().unwrap().push(e)),
        };
        thread::spawn(move || run(session));

        // Collect ~2 s of output.
        let mut samples = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(15);
        while samples.len() < device_rate * 2 * 2 && Instant::now() < deadline {
            while let Ok(s) = consumer.pop() {
                samples.push(s);
            }
            thread::sleep(Duration::from_millis(5));
        }
        cancel.store(true, Ordering::Relaxed);

        let events = events.lock().unwrap();
        let codec = events.iter().find_map(|e| match e {
            PlayerEvent::State { state: PlayerState::Playing, codec, .. } => codec.clone(),
            _ => None,
        });
        assert_eq!(codec.as_deref(), Some(expected_codec), "events: {events:?}");
        assert!(
            events.iter().any(|e| matches!(e, PlayerEvent::Title { title, .. } if title == "Artist - Song")),
            "no title event: {events:?}"
        );
        assert!(samples.len() >= device_rate * 2 * 2, "only {} samples", samples.len());
        let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
        assert!(rms > 0.05, "output is silent (rms {rms})");
    }

    #[test]
    fn plays_mp3_stream() {
        assert_plays("tone-44k.mp3", "audio/mpeg", "MP3");
    }

    #[test]
    fn plays_aac_adts_stream_through_fdk() {
        assert_plays("tone-48k.aac", "audio/aac", "AAC");
    }

    #[test]
    fn plays_ogg_vorbis_stream() {
        assert_plays("tone-22k.ogg", "application/ogg", "VORBIS");
    }

    #[test]
    fn backoff_doubles_up_to_ten_seconds() {
        let secs: Vec<u64> = (1..=6).map(|n| backoff(n).as_secs()).collect();
        assert_eq!(secs, vec![1, 2, 4, 8, 10, 10]);
    }

    /// The test server closes the connection at the end of the file, like a station dropping
    /// the stream: the decoder reports "reconnecting" and plays again.
    #[test]
    fn reconnects_after_the_stream_drops() {
        let body = std::fs::read(format!("{}/tests/fixtures/tone-44k.mp3", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let url = serve_icy(body, "audio/mpeg", "Artist - Song");
        let (producer, mut consumer) = rtrb::RingBuffer::new(48_000 * 2 * 10);
        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink_events = events.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let session = Session {
            station_id: "test".into(),
            url,
            device_rate: 48_000,
            producer,
            cancel: cancel.clone(),
            finished: finished.clone(),
            leveler: Leveler::new(48_000, "test", Default::default(), Default::default()),
            resume: false,
            client: Client::builder().no_proxy().build().unwrap(),
            events: EventSink::new(move |e| sink_events.lock().unwrap().push(e)),
        };
        thread::spawn(move || run(session));

        let states = || -> Vec<PlayerState> {
            events
                .lock()
                .unwrap()
                .iter()
                .filter_map(|e| match e {
                    PlayerEvent::State { state, .. } => Some(*state),
                    _ => None,
                })
                .collect()
        };
        let deadline = Instant::now() + Duration::from_secs(20);
        while states().iter().filter(|s| **s == PlayerState::Playing).count() < 2 && Instant::now() < deadline {
            while consumer.pop().is_ok() {}
            thread::sleep(Duration::from_millis(5));
        }
        cancel.store(true, Ordering::Relaxed);
        let states = states();
        let reconnect = states.iter().position(|s| *s == PlayerState::Reconnecting);
        let second_play = states.iter().rposition(|s| *s == PlayerState::Playing);
        assert_eq!(states.first(), Some(&PlayerState::Connecting), "{states:?}");
        assert!(reconnect.is_some() && second_play > reconnect, "{states:?}");
        assert!(!states.contains(&PlayerState::Error), "{states:?}");
        thread::sleep(Duration::from_millis(200));
        assert!(finished.load(Ordering::Relaxed));
    }

    #[test]
    fn push_all_stops_when_cancelled() {
        let (mut producer, _consumer) = rtrb::RingBuffer::new(4);
        let cancel = AtomicBool::new(true);
        assert!(!push_all(&mut producer, &[0.0; 8], &cancel));
    }
}
