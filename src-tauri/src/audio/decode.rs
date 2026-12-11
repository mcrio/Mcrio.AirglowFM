//! The decoder thread: HTTP stream → Symphonia → stereo f32 → resampler → ring buffer.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use rtrb::Producer;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSourceStream, ReadOnlySource};
use symphonia::core::meta::MetadataOptions;

use super::resample::StereoResampler;
use super::source::{self, StreamInfo};
use super::{EventSink, PlayerEvent, PlayerState};

/// Retries after the stream drops or fails, before giving up.
const MAX_RETRIES: u32 = 4;
/// A connection that played at least this long resets the retry counter.
const STABLE_AFTER: Duration = Duration::from_secs(15);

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
    pub client: Client,
    pub events: EventSink,
}

enum Outcome {
    Cancelled,
    /// The server closed the stream; reconnect.
    Ended,
}

/// Runs until cancelled or until the station fails too many times in a row.
pub fn run(mut s: Session) {
    let mut failures = 0;
    loop {
        if s.cancel.load(Ordering::Relaxed) {
            return;
        }
        s.events.emit(PlayerEvent::state(&s.station_id, PlayerState::Connecting));
        let started = Instant::now();
        let result = play_once(&mut s);
        if started.elapsed() >= STABLE_AFTER {
            failures = 0;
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
        log::warn!("stream {} failed ({failures}/{MAX_RETRIES}): {reason}", s.station_id);
        if failures > MAX_RETRIES {
            s.events.emit(PlayerEvent::error(&s.station_id, reason));
            return;
        }
        // 1 s, 2 s, 4 s, 8 s; cancellable.
        let wait = Duration::from_secs(1 << (failures - 1).min(3));
        let until = Instant::now() + wait;
        while Instant::now() < until {
            if s.cancel.load(Ordering::Relaxed) {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}

fn play_once(s: &mut Session) -> Result<Outcome, String> {
    let events = s.events.clone();
    let station_id = s.station_id.clone();
    let (reader, info) = source::open_stream(&s.client, &s.url, move |title| {
        events.emit(PlayerEvent::title(&station_id, title));
    })?;

    let mut hint = Hint::new();
    if let Some(ext) = source::hint_extension(info.content_type.as_deref()) {
        hint.with_extension(ext);
    }
    let mss = MediaSourceStream::new(Box::new(ReadOnlySource::new(reader)), Default::default());
    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| format!("Unrecognised stream format: {e}"))?;

    let track = format.default_track(TrackType::Audio).ok_or("The stream has no audio")?;
    let track_id = track.id;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("The stream's audio format is missing")?;
    let mut decoder = codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|e| format!("Unsupported audio codec: {e}"))?;
    let codec_name = codec_label(&info, decoder.codec_info().short_name);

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

        if !push_all(&mut s.producer, &resampled, &s.cancel) {
            return Ok(Outcome::Cancelled);
        }
        if !announced {
            announced = true;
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
mod tests {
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
    fn serve_icy(body: Vec<u8>, content_type: &'static str, title: &'static str) -> String {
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
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nicy-metaint: {METAINT}\r\nicy-br: 32\r\nConnection: close\r\n\r\n"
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
    fn push_all_stops_when_cancelled() {
        let (mut producer, _consumer) = rtrb::RingBuffer::new(4);
        let cancel = AtomicBool::new(true);
        assert!(!push_all(&mut producer, &[0.0; 8], &cancel));
    }
}
