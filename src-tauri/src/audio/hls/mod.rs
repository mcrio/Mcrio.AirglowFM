//! HLS stations: a playlist that keeps growing, with the audio in pieces of a few seconds each.
//!
//! `download.rs` fetches the playlist and the pieces ahead of time on a thread of its own, `unpack.rs`
//! takes the audio out of them, and the reader here hands it to the decoder as one endless stream, so
//! the rest of the player doesn't know about pieces.

mod download;
mod id3;
mod playlist;
mod ts;
mod unpack;

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use reqwest::Url;
use reqwest::blocking::Client;

use self::download::Downloader;
use self::playlist::Playlist;
use self::unpack::{Format, Piece};
use super::source::{MAX_PLAYLIST_BYTES, StreamInfo};

type Body = Box<dyn Read + Send>;

/// Whether an .m3u8 belongs to an HLS stream; a plain list of stream links has no such tags.
pub fn is_hls(playlist: &str) -> bool {
    playlist.contains("#EXT-X-")
}

/// Starts an HLS station from its playlist, which was loaded from `url`. Waits for the first piece,
/// so a station that doesn't work fails here.
pub fn open(
    client: &Client,
    url: Url,
    playlist: &str,
    deadline: Option<Instant>,
    on_title: impl Fn(String) + Send + 'static,
) -> Result<(Body, StreamInfo), String> {
    let cut_off = playlist.len() as u64 >= MAX_PLAYLIST_BYTES;
    let (url, media) = match playlist::parse(playlist, &url)? {
        // A long list misses its end, which is where live is.
        Playlist::Media(_) if cut_off => download::first_working(client, vec![url])?,
        Playlist::Media(media) => (url, media),
        Playlist::Master(choices) => download::first_working(client, choices)?,
    };
    // One piece waits here, a second one in the downloader's hands.
    let (tx, rx) = sync_channel(1);
    let closed = Arc::new(AtomicBool::new(false));
    let downloader = Downloader::new(client.clone(), url, tx, closed.clone());
    std::thread::Builder::new()
        .name("hls-download".into())
        .spawn(move || downloader.run(media))
        .map_err(|e| format!("Can't connect to the station: {e}"))?;

    let mut feed = Feed { rx, closed, deadline, on_title: Box::new(on_title), last_title: None };
    let first = feed.next()?.ok_or("The stream has no audio")?;
    let info = StreamInfo {
        content_type: Some(first.format.content_type().into()),
        bitrate_kbps: first.bitrate_kbps(),
        name: None,
        sections: Some(Sections::default()),
    };
    let sections = info.sections.clone().unwrap_or_default();
    Ok((Box::new(SectionReader::new(feed, first, sections)), info))
}

/// The receiving end of the downloader; dropping it stops the download.
struct Feed {
    rx: Receiver<Result<Piece, String>>,
    closed: Arc<AtomicBool>,
    deadline: Option<Instant>,
    on_title: Box<dyn Fn(String) + Send>,
    /// Stations repeat the title in every piece.
    last_title: Option<String>,
}

impl Feed {
    /// Waits for the next piece. None: the stream is over.
    fn next(&mut self) -> Result<Option<Piece>, String> {
        let received = match self.deadline {
            None => self.rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(deadline) => self.rx.recv_timeout(deadline.saturating_duration_since(Instant::now())),
        };
        match received {
            Ok(piece) => piece.map(Some),
            Err(RecvTimeoutError::Disconnected) => Ok(None),
            Err(RecvTimeoutError::Timeout) => Err("Can't connect to the station: timed out".into()),
        }
    }

    fn title(&mut self, title: String) {
        if self.last_title.as_ref() != Some(&title) {
            (self.on_title)(title.clone());
            self.last_title = Some(title);
        }
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Relaxed);
    }
}

/// Where a stream goes on after its audio format changed (say, for an advert). A demuxer can't follow
/// such a change, so its reader ends there, and the next one is picked up here.
#[derive(Clone, Default)]
pub struct Sections(Arc<Mutex<Option<(Feed, Piece)>>>);

impl std::fmt::Debug for Sections {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Sections")
    }
}

impl Sections {
    /// The next section and its content type. None: the stream is over.
    pub fn next(&self) -> Option<(Body, &'static str)> {
        let (feed, piece) = self.0.lock().unwrap_or_else(|e| e.into_inner()).take()?;
        let content_type = piece.format.content_type();
        Some((Box::new(SectionReader::new(feed, piece, self.clone())), content_type))
    }
}

/// The audio of consecutive pieces in the same format.
struct SectionReader {
    /// None once the section or the stream has ended.
    feed: Option<Feed>,
    format: Format,
    piece: Piece,
    pos: usize,
    sections: Sections,
}

impl SectionReader {
    fn new(feed: Feed, mut first: Piece, sections: Sections) -> Self {
        // An MP4 stream starts with its headers.
        if let Format::Mp4(init) = &first.format {
            first.data.splice(0..0, init.iter().copied());
        }
        Self { feed: Some(feed), format: first.format.clone(), piece: first, pos: 0, sections }
    }
}

impl Read for SectionReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let Some(feed) = self.feed.as_mut() else { return Ok(0) };
        while self.pos == self.piece.data.len() {
            let Some(next) = feed.next().map_err(std::io::Error::other)? else {
                self.feed = None;
                return Ok(0);
            };
            if next.restart || !self.format.continues_as(&next.format) {
                let slot = self.feed.take().map(|feed| (feed, next));
                *self.sections.0.lock().unwrap_or_else(|e| e.into_inner()) = slot;
                return Ok(0);
            }
            self.piece = next;
            self.pos = 0;
        }
        while self.piece.titles.first().is_some_and(|(at, _)| *at <= self.pos) {
            feed.title(self.piece.titles.remove(0).1);
        }
        let n = (&self.piece.data[self.pos..]).read(buf)?;
        self.pos += n;
        Ok(n)
    }
}

#[cfg(test)]
mod tests;
