//! Opening a station's HTTP stream: playlist resolution and ICY metadata. HLS is in `hls/`.

use std::io::Read;
use std::sync::Mutex;
use std::time::Instant;

use icy_metadata::{IcyHeaders, IcyMetadataReader};
use reqwest::blocking::{Client, Response};
use reqwest::header::{CONTENT_TYPE, HeaderMap};

use super::hls::{self, Sections};

/// What we learn about a stream from its HTTP response.
#[derive(Clone, Debug, Default)]
pub struct StreamInfo {
    pub content_type: Option<String>,
    pub bitrate_kbps: Option<u32>,
    /// The station's own name, if the server sends one.
    pub name: Option<String>,
    /// Only for HLS: where the stream goes on when a reader ends because the format changed.
    pub sections: Option<Sections>,
}

/// Most bytes handed over per read. The ICY reader waits until it has filled the whole request, and
/// Symphonia asks for up to 32 KB: 4 to 8 seconds of a 64 or 32 kbps station, longer than our buffer.
const MAX_READ_BYTES: usize = 512;

/// The stream body with ICY metadata blocks removed.
/// Symphonia needs `Send + Sync`; the mutex provides `Sync` for the HTTP body.
pub struct StreamReader {
    body: Mutex<Box<dyn Read + Send>>,
    deadline: Option<Instant>,
}

impl StreamReader {
    pub fn new(body: Box<dyn Read + Send>, deadline: Option<Instant>) -> Self {
        Self { body: Mutex::new(body), deadline }
    }
}

impl Read for StreamReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.deadline.is_some_and(|d| Instant::now() > d) {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        let len = buf.len().min(MAX_READ_BYTES);
        self.body.get_mut().unwrap_or_else(|e| e.into_inner()).read(&mut buf[..len])
    }
}

/// Max playlist hops (a .pls pointing at an .m3u pointing at the stream).
const MAX_PLAYLIST_DEPTH: usize = 3;
/// Playlists are a few lines; this stops a "playlist" link that is really an endless stream.
pub(super) const MAX_PLAYLIST_BYTES: u64 = 256 * 1024;

/// Connects to `url`, follows .pls/.m3u playlists (HLS ones too), asks for ICY metadata and returns a reader
/// of pure audio bytes, which fail once `deadline` has passed (None: read for as long as it plays).
/// `on_title` is called with each new song title.
pub fn open_stream(
    client: &Client,
    url: &str,
    deadline: Option<Instant>,
    on_title: impl Fn(String) + Send + Sync + 'static,
) -> Result<(StreamReader, StreamInfo), String> {
    let mut url = url.to_string();
    for _ in 0..=MAX_PLAYLIST_DEPTH {
        let response = client
            .get(&url)
            .header("Icy-MetaData", "1")
            .send()
            .and_then(Response::error_for_status)
            .map_err(|e| format!("Can't connect to the station: {}", without_url(&e)))?;

        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.split(';').next().unwrap_or("").trim().to_ascii_lowercase());

        if is_playlist(content_type.as_deref(), &url) {
            let base = response.url().clone();
            let mut body = Vec::new();
            response
                .take(MAX_PLAYLIST_BYTES)
                .read_to_end(&mut body)
                .map_err(|e| format!("Can't read the playlist: {e}"))?;
            let body = String::from_utf8_lossy(&body);
            if hls::is_hls(&body) {
                let (body, info) = hls::open(client, base, &body, deadline, on_title)?;
                return Ok((StreamReader::new(body, deadline), info));
            }
            url = first_stream_url(&body).ok_or("The station's playlist has no stream address")?;
            continue;
        }

        let icy = IcyHeaders::parse_from_headers(response.headers());
        let info = StreamInfo {
            content_type,
            bitrate_kbps: icy.bitrate(),
            name: station_name(response.headers()),
            sections: None,
        };
        let reader = IcyMetadataReader::new(response, icy.metadata_interval(), move |meta| {
            if let Ok(meta) = meta {
                if let Some(title) = meta.stream_title() {
                    let title = title.trim();
                    if !title.is_empty() {
                        on_title(title.to_string());
                    }
                }
            }
        });
        return Ok((StreamReader::new(Box::new(reader), deadline), info));
    }
    Err("The station's playlist points to too many other playlists".into())
}

/// The station's name from the ICY headers. Read from the raw bytes: names are often not ASCII, as
/// UTF-8 or as Latin-1 from older servers. What servers send when nobody set a name doesn't count.
fn station_name(headers: &HeaderMap) -> Option<String> {
    const PLACEHOLDERS: &[&str] =
        &["no name", "unspecified name", "default stream", "my station name", "this is my server name", "stream name"];
    const MAX_CHARS: usize = 120;
    let raw = headers.get("icy-name").or_else(|| headers.get("ice-name"))?.as_bytes();
    let text = match std::str::from_utf8(raw) {
        Ok(text) => text.to_string(),
        Err(_) => raw.iter().map(|&b| b as char).collect(),
    };
    let name = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let real = name.chars().any(char::is_alphanumeric) && !PLACEHOLDERS.contains(&name.to_lowercase().as_str());
    real.then(|| name.chars().take(MAX_CHARS).collect())
}

/// Error text without the request URL (reqwest includes it, and it's long and noisy in the UI).
pub(super) fn without_url(e: &reqwest::Error) -> String {
    let mut msg = e.to_string();
    if let Some(url) = e.url() {
        msg = msg.replace(&format!(" for url ({url})"), "").replace(&format!(" ({url})"), "");
    }
    msg
}

fn is_playlist(content_type: Option<&str>, url: &str) -> bool {
    const PLAYLIST_TYPES: &[&str] = &[
        "audio/x-scpls",
        "audio/scpls",
        "audio/x-mpegurl",
        "audio/mpegurl",
        "application/x-mpegurl",
        "application/vnd.apple.mpegurl",
        "application/pls+xml",
    ];
    if let Some(ct) = content_type {
        if PLAYLIST_TYPES.contains(&ct) {
            return true;
        }
        if ct.starts_with("audio/") || ct == "application/ogg" {
            return false;
        }
    }
    let path = url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    path.ends_with(".pls") || path.ends_with(".m3u") || path.ends_with(".m3u8")
}

/// First http(s) URL in a .pls (`File1=...`) or .m3u playlist.
fn first_stream_url(body: &str) -> Option<String> {
    body.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('['))
        .map(|l| match l.split_once('=') {
            Some((key, value)) if key.to_ascii_lowercase().starts_with("file") => value.trim(),
            _ => l,
        })
        .find(|l| l.starts_with("http://") || l.starts_with("https://"))
        .map(str::to_string)
}

/// A Symphonia format hint from the HTTP content type.
pub fn hint_extension(content_type: Option<&str>) -> Option<&'static str> {
    Some(match content_type? {
        "audio/mpeg" | "audio/mp3" | "audio/mpeg3" | "audio/x-mpeg" => "mp3",
        "audio/aac" | "audio/aacp" | "audio/x-aac" | "audio/x-aacp" => "aac",
        "audio/mp4" | "audio/x-m4a" => "m4a",
        "audio/ogg" | "application/ogg" | "audio/vorbis" | "audio/opus" | "audio/x-ogg" => "ogg",
        "audio/flac" | "audio/x-flac" => "flac",
        "audio/wav" | "audio/x-wav" | "audio/wave" => "wav",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pls() {
        let pls = "[playlist]\nNumberOfEntries=2\nFile1=http://a.example/stream\nTitle1=A\nFile2=http://b.example/\n";
        assert_eq!(first_stream_url(pls).as_deref(), Some("http://a.example/stream"));
    }

    #[test]
    fn parses_m3u() {
        let m3u = "#EXTM3U\n#EXTINF:-1,Station\nhttps://a.example/live.mp3\n";
        assert_eq!(first_stream_url(m3u).as_deref(), Some("https://a.example/live.mp3"));
    }

    #[test]
    fn detects_playlists() {
        assert!(is_playlist(Some("audio/x-scpls"), "http://x/listen"));
        assert!(is_playlist(None, "http://x/listen.pls?sid=1"));
        assert!(!is_playlist(Some("audio/mpeg"), "http://x/listen.m3u"));
        assert!(!is_playlist(None, "http://x/stream"));
    }

    #[test]
    fn reads_the_station_name() {
        let name = |bytes: &[u8]| {
            let mut headers = HeaderMap::new();
            headers.insert("icy-name", reqwest::header::HeaderValue::from_bytes(bytes).unwrap());
            station_name(&headers)
        };
        assert_eq!(name("  Radio  Čačak ".as_bytes()).as_deref(), Some("Radio Čačak"));
        assert_eq!(name(b"Caf\xe9 del Mar").as_deref(), Some("Café del Mar"));
        for nothing in ["", " - ", "no name", "Unspecified name"] {
            assert_eq!(name(nothing.as_bytes()), None);
        }
        assert_eq!(station_name(&HeaderMap::new()), None);
    }

    /// A low-bitrate station sends a little at a time: what has arrived must not wait for a full block.
    #[test]
    fn a_large_read_returns_the_audio_that_has_arrived() {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/stream", listener.local_addr().unwrap());
        let (done, wait) = std::sync::mpsc::channel::<()>();
        let server = std::thread::spawn(move || {
            let (mut conn, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(conn.try_clone().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                line.clear();
            }
            conn.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: audio/aacp\r\nicy-metaint: 16000\r\n\r\n").unwrap();
            conn.write_all(&[7; 2048]).unwrap();
            // Nothing more until the test is over.
            let _ = wait.recv();
        });
        let client = Client::builder().no_proxy().timeout(std::time::Duration::from_secs(3)).build().unwrap();
        let (mut stream, _) = open_stream(&client, &url, None, |_| {}).unwrap();
        let mut buf = vec![0; 32 * 1024];
        let n = stream.read(&mut buf).expect("waited for a full block");
        assert!(n > 0 && buf[..n].iter().all(|b| *b == 7), "{n} bytes");
        drop(done);
        server.join().unwrap();
    }

    #[test]
    fn maps_content_types() {
        assert_eq!(hint_extension(Some("audio/aacp")), Some("aac"));
        assert_eq!(hint_extension(Some("audio/mpeg")), Some("mp3"));
        assert_eq!(hint_extension(Some("text/html")), None);
    }
}
