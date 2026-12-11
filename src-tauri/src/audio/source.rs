//! Opening a station's HTTP stream: playlist resolution and ICY metadata.

use std::io::Read;
use std::sync::Mutex;

use icy_metadata::{IcyHeaders, IcyMetadataReader};
use reqwest::blocking::{Client, Response};
use reqwest::header::CONTENT_TYPE;

/// What we learn about a stream from its HTTP response.
#[derive(Clone, Debug, Default)]
pub struct StreamInfo {
    pub content_type: Option<String>,
    pub bitrate_kbps: Option<u32>,
}

/// The stream body with ICY metadata blocks removed.
/// Symphonia needs `Send + Sync`; the mutex provides `Sync` for the HTTP body.
pub struct StreamReader(Mutex<Box<dyn Read + Send>>);

impl Read for StreamReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.get_mut().unwrap_or_else(|e| e.into_inner()).read(buf)
    }
}

/// Max playlist hops (a .pls pointing at an .m3u pointing at the stream).
const MAX_PLAYLIST_DEPTH: usize = 3;

/// Connects to `url`, follows .pls/.m3u playlists, asks for ICY metadata and returns a reader
/// of pure audio bytes. `on_title` is called with each new song title.
pub fn open_stream(
    client: &Client,
    url: &str,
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
            let body = response.text().map_err(|e| format!("Can't read the playlist: {}", without_url(&e)))?;
            if body.contains("#EXT-X-") {
                return Err("This station uses HLS, which Airglow FM doesn't support yet".into());
            }
            url = first_stream_url(&body).ok_or("The station's playlist has no stream address")?;
            continue;
        }

        let icy = IcyHeaders::parse_from_headers(response.headers());
        let info = StreamInfo { content_type, bitrate_kbps: icy.bitrate() };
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
        return Ok((StreamReader(Mutex::new(Box::new(reader))), info));
    }
    Err("The station's playlist points to too many other playlists".into())
}

/// Error text without the request URL (reqwest includes it, and it's long and noisy in the UI).
fn without_url(e: &reqwest::Error) -> String {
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
        "audio/ogg" | "application/ogg" | "audio/vorbis" | "audio/x-ogg" => "ogg",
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
    fn maps_content_types() {
        assert_eq!(hint_extension(Some("audio/aacp")), Some("aac"));
        assert_eq!(hint_extension(Some("audio/mpeg")), Some("mp3"));
        assert_eq!(hint_extension(Some("text/html")), None);
    }
}
