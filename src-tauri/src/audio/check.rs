//! Tests a stream link before the user's own station is saved: connects, follows playlists and
//! decodes until the first sound. Nothing is played.

use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use serde::Serialize;
use symphonia::core::errors::Error as SymError;

use super::decode::{self, OpenStream};

/// For the whole test, so a link that keeps sending something else doesn't hold it up forever.
const TIME_LIMIT: Duration = Duration::from_secs(20);
/// Radio streams often start mid-frame; the player skips as many bad packets.
const MAX_BAD_PACKETS: u32 = 50;

/// Mirrored by `StreamCheck` in `src/lib/types.ts`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamCheck {
    /// The station's own name, if the server sends one.
    pub name: Option<String>,
    pub codec: String,
    pub bitrate_kbps: Option<u32>,
}

/// Blocking: call it on a thread of its own.
pub fn check(url: &str) -> Result<StreamCheck, String> {
    let client = super::http_client().map_err(|e| format!("Can't connect to the station: {e}"))?;
    check_with(&client, url, TIME_LIMIT)
}

fn check_with(client: &Client, url: &str, limit: Duration) -> Result<StreamCheck, String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("This station has no playable stream address".into());
    }
    let deadline = Instant::now() + limit;
    first_sound(client, url, deadline).map_err(|e| {
        // Running out of time surfaces as whatever step was reading just then.
        if Instant::now() > deadline { "Can't connect to the station: timed out".into() } else { e }
    })
}

fn first_sound(client: &Client, url: &str, deadline: Instant) -> Result<StreamCheck, String> {
    let OpenStream { mut format, track_id, mut decoder, codec_name, info } =
        decode::open(client, url, Some(deadline), |_| {})?;
    let mut bad_packets = 0;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => return Err("The stream has no audio".into()),
            Err(e) => return Err(format!("Stream error: {e}")),
        };
        if packet.track_id != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buf) if buf.frames() > 0 => {
                return Ok(StreamCheck { name: info.name, codec: codec_name, bitrate_kbps: info.bitrate_kbps });
            }
            Ok(_) => {}
            Err(SymError::DecodeError(_)) if bad_packets < MAX_BAD_PACKETS => bad_packets += 1,
            Err(e) => return Err(format!("Can't decode the stream: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::thread;

    use super::super::decode::tests::serve_icy;
    use super::*;

    fn check_local(url: &str, limit: Duration) -> Result<StreamCheck, String> {
        check_with(&Client::builder().no_proxy().build().unwrap(), url, limit)
    }

    /// Answers every request with this body; an `endless` one then repeats it slowly.
    fn serve(content_type: &'static str, body: String, endless: bool) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            for mut conn in listener.incoming().flatten() {
                let mut reader = BufReader::new(conn.try_clone().unwrap());
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                    line.clear();
                }
                let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nConnection: close\r\n\r\n");
                let mut sent = conn.write_all(head.as_bytes()).and_then(|_| conn.write_all(body.as_bytes()));
                while endless && sent.is_ok() {
                    thread::sleep(Duration::from_millis(20));
                    sent = conn.write_all(body.as_bytes());
                }
            }
        });
        format!("http://{addr}/")
    }

    fn mp3_station() -> String {
        let body = std::fs::read(format!("{}/tests/fixtures/tone-44k.mp3", env!("CARGO_MANIFEST_DIR"))).unwrap();
        serve_icy(body, "audio/mpeg", "Artist - Song")
    }

    #[test]
    fn reports_name_and_format_through_a_playlist() {
        let playlist = serve("audio/x-scpls", format!("[playlist]\nFile1={}\n", mp3_station()), false);
        let found = check_local(&playlist, TIME_LIMIT).unwrap();
        assert_eq!(found.name.as_deref(), Some("Test FM"));
        assert_eq!((found.codec.as_str(), found.bitrate_kbps), ("MP3", Some(32)));
    }

    #[test]
    fn explains_links_that_are_not_streams() {
        let page = serve("text/html; charset=utf-8", "<!doctype html><p>Radio</p>".repeat(50), false);
        assert_eq!(check_local(&page, TIME_LIMIT).unwrap_err(), "This link opens a web page, not a stream");
        let locked = "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXT-X-KEY:METHOD=AES-128,URI=\"key\"\n#EXTINF:6,\na.ts\n";
        let hls = serve("application/vnd.apple.mpegurl", locked.into(), false);
        assert!(check_local(&hls, TIME_LIMIT).unwrap_err().starts_with("This station's stream is encrypted"));
        assert!(check_local("file:///etc/passwd", TIME_LIMIT).is_err());
    }

    #[test]
    fn gives_up_on_an_endless_link_without_sound() {
        let noise = serve("audio/mpeg", "not audio ".into(), true);
        let started = Instant::now();
        let error = check_local(&noise, Duration::from_millis(500)).unwrap_err();
        assert_eq!(error, "Can't connect to the station: timed out");
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
