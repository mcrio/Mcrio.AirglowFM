//! The decoder thread: HTTP stream → Symphonia → stereo f32 → resampler → loudness measurement → ring buffer.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use rtrb::Producer;
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::{MediaSourceStream, ReadOnlySource};
use symphonia::core::meta::{MetadataOptions, StandardTag};

use super::hls::Sections;
use super::loudness::Leveler;
use super::resample::StereoResampler;
use super::source::{self, StreamInfo, StreamReader};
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
        registry.register_audio_decoder::<symphonia_adapter_libopus::OpusDecoder>();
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
    let format = probe(reader, &info)?;
    let Track { track_id, decoder, codec_name } = find_track(format.as_ref(), &info)?;
    Ok(OpenStream { format, track_id, decoder, codec_name, info })
}

/// Finds out the container format and reads its headers.
fn probe(reader: StreamReader, info: &StreamInfo) -> Result<Box<dyn FormatReader>, String> {
    let mut hint = Hint::new();
    if let Some(ext) = source::hint_extension(info.content_type.as_deref()) {
        hint.with_extension(ext);
    }
    let mss = MediaSourceStream::new(Box::new(ReadOnlySource::new(reader)), Default::default());
    symphonia::default::get_probe().probe(&hint, mss, FormatOptions::default(), MetadataOptions::default()).map_err(
        |e| match info.content_type.as_deref() {
            Some("text/html" | "application/xhtml+xml") => "This link opens a web page, not a stream".to_string(),
            _ => format!("Unrecognised stream format: {e}"),
        },
    )
}

/// The audio track being played and the decoder for it.
struct Track {
    track_id: u32,
    decoder: Box<dyn AudioDecoder>,
    codec_name: String,
}

fn find_track(format: &dyn FormatReader, info: &StreamInfo) -> Result<Track, String> {
    let track = format.default_track(TrackType::Audio).ok_or("The stream has no audio")?;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("The stream's audio format is missing")?;
    let decoder = codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|e| format!("Unsupported audio codec: {e}"))?;
    let codec_name = codec_label(info, decoder.codec_info().short_name);
    Ok(Track { track_id: track.id, decoder, codec_name })
}

fn audio_params(format: &dyn FormatReader) -> Option<&AudioCodecParameters> {
    format.default_track(TrackType::Audio)?.codec_params.as_ref()?.audio()
}

/// Whether one decoder can go on from the first stream to the second.
fn same_codec(a: &dyn FormatReader, b: &dyn FormatReader) -> bool {
    let (Some(a), Some(b)) = (audio_params(a), audio_params(b)) else { return false };
    a.codec == b.codec && a.sample_rate == b.sample_rate && a.channels == b.channels && a.extra_data == b.extra_data
}

/// The song title from an Ogg stream's comments. Ogg stations send titles there instead of as ICY
/// metadata. Other formats are left out: their tags describe a file, not the song on air.
fn ogg_title(format: &mut dyn FormatReader) -> Option<String> {
    if format.format_info().short_name != "ogg" {
        return None;
    }
    let mut metadata = format.metadata();
    let tags = &metadata.skip_to_latest()?.media.tags;
    let find = |pick: fn(&StandardTag) -> Option<&Arc<String>>| {
        tags.iter().filter_map(|t| t.std.as_ref()).find_map(pick).map(|s| s.trim()).filter(|s| !s.is_empty())
    };
    let title = find(|t| if let StandardTag::TrackTitle(s) = t { Some(s) } else { None })?;
    let artist = find(|t| if let StandardTag::Artist(s) = t { Some(s) } else { None });
    Some(match artist {
        Some(artist) => format!("{artist} - {title}"),
        None => title.to_string(),
    })
}

fn play_once(s: &mut Session, played: &mut bool) -> Result<Outcome, String> {
    let events = s.events.clone();
    let station_id = s.station_id.clone();
    let OpenStream { mut format, mut track_id, mut decoder, mut codec_name, mut info } =
        open(&s.client, &s.url, None, move |title| {
            events.emit(PlayerEvent::title(&station_id, title));
        })?;
    if let Some(title) = ogg_title(format.as_mut()) {
        s.events.emit(PlayerEvent::title(&s.station_id, title));
    }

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
            Ok(Some(p)) => Some(p),
            Ok(None) => None,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => None,
            // Ogg stations start a new section, with its own headers and comments, for each song.
            // The resampler stays, so the sound goes on without a gap.
            Err(SymError::ResetRequired) => {
                let next = find_track(format.as_ref(), &info)?;
                if next.codec_name != codec_name {
                    announced = false;
                }
                Track { track_id, decoder, codec_name } = next;
                if let Some(title) = ogg_title(format.as_mut()) {
                    s.events.emit(PlayerEvent::title(&s.station_id, title));
                }
                continue;
            }
            Err(e) => return Err(format!("Stream error: {e}")),
        };
        let Some(packet) = packet else {
            // An HLS station may go on in another format. The resampler stays here too.
            let Some((body, content_type)) = info.sections.as_ref().and_then(Sections::next) else {
                return Ok(Outcome::Ended);
            };
            info.content_type = Some(content_type.into());
            let next_format = probe(StreamReader::new(body, None), &info)?;
            let next = find_track(next_format.as_ref(), &info)?;
            if next.codec_name != codec_name {
                announced = false;
            }
            track_id = next.track_id;
            codec_name = next.codec_name;
            if !same_codec(format.as_ref(), next_format.as_ref()) {
                decoder = next.decoder;
            }
            format = next_format;
            continue;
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
    fn plays_ogg_opus_stream() {
        assert_plays("tone-48k.opus", "audio/ogg", "OPUS");
    }

    /// Plays an Ogg fixture from a server that sends no ICY title.
    fn play_ogg_to_end(body: Vec<u8>) -> (Vec<PlayerEvent>, f32) {
        play_url_to_end(serve_icy(body, "application/ogg", ""))
    }

    /// For the HLS tests: the codecs announced, the seconds of sound and the titles.
    pub fn play_to_end(url: &str) -> (Vec<String>, f32, Vec<String>) {
        let (events, secs) = play_url_to_end(url.to_string());
        let codecs = events.iter().filter_map(|e| match e {
            PlayerEvent::State { codec, .. } => codec.clone(),
            _ => None,
        });
        (codecs.collect(), secs, titles(&events).into_iter().map(String::from).collect())
    }

    /// Returns the events up to the end of the stream plus the seconds of sound that came out.
    fn play_url_to_end(url: String) -> (Vec<PlayerEvent>, f32) {
        let (producer, mut consumer) = rtrb::RingBuffer::new(48_000 * 2 * 10);
        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink_events = events.clone();
        let mut session = Session {
            station_id: "test".into(),
            url,
            device_rate: 48_000,
            producer,
            cancel: Arc::new(AtomicBool::new(false)),
            finished: Arc::new(AtomicBool::new(false)),
            leveler: Leveler::new(48_000, "test", Default::default(), Default::default()),
            resume: false,
            client: Client::builder().no_proxy().build().unwrap(),
            events: EventSink::new(move |e| sink_events.lock().unwrap().push(e)),
        };
        // The ring holds more than the fixture, so this returns without a reader.
        let outcome = play_once(&mut session, &mut false);
        assert!(matches!(outcome, Ok(Outcome::Ended)), "{:?}", outcome.err());
        let samples = std::iter::from_fn(|| consumer.pop().ok()).count();
        let events = std::mem::take(&mut *events.lock().unwrap());
        (events, samples as f32 / 2.0 / 48_000.0)
    }

    fn titles(events: &[PlayerEvent]) -> Vec<&str> {
        events
            .iter()
            .filter_map(|e| match e {
                PlayerEvent::Title { title, .. } => Some(title.as_str()),
                _ => None,
            })
            .collect()
    }

    /// songs.ogg is two songs of 1.5 s joined the way Ogg stations send them, each with its own
    /// headers and title, at different sample rates.
    #[test]
    fn ogg_stream_plays_on_through_a_song_change() {
        let (events, secs) = play_ogg_to_end(fixture("songs.ogg"));
        assert_eq!(titles(&events), ["First Artist - First Song", "Second Artist - Second Song"]);
        assert!((2.8..3.2).contains(&secs), "{secs} s of sound");
        let playing = events.iter().filter(|e| matches!(e, PlayerEvent::State { .. })).count();
        assert_eq!(playing, 1, "{events:?}");
    }

    #[test]
    fn ogg_stream_can_change_codec() {
        let (events, secs) = play_ogg_to_end([fixture("tone-48k.opus"), fixture("songs.ogg")].concat());
        assert_eq!(titles(&events).first(), Some(&"Opus Artist - Opus Song"));
        assert!((5.8..6.2).contains(&secs), "{secs} s of sound");
        let codecs: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                PlayerEvent::State { codec, .. } => codec.as_deref(),
                _ => None,
            })
            .collect();
        assert_eq!(codecs, ["OPUS", "VORBIS"]);
    }

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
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
