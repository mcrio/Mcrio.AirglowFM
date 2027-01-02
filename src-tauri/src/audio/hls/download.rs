//! The download thread: follows the playlist and fetches the pieces before they are needed.

use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::SyncSender;
use std::time::{Duration, Instant};

use reqwest::blocking::{Client, Response};
use reqwest::header::RANGE;
use reqwest::{StatusCode, Url};

use super::playlist::{self, Media, Playlist, Resource, Segment};
use super::unpack::{Piece, Unpacker};
use crate::audio::source::without_url;

/// Stations that let listeners go back hours have long playlists.
const MAX_PLAYLIST_BYTES: u64 = 4 * 1024 * 1024;
const MAX_PIECE_BYTES: u64 = 32 * 1024 * 1024;
/// Waits before asking again for a piece that failed: it may be listed a moment too early.
const PIECE_RETRIES: [Duration; 2] = [Duration::from_millis(500), Duration::from_millis(1500)];
/// Missing pieces are skipped, but this many in a row means the stream is broken.
const MAX_MISSING: u32 = 3;
/// How many of the offered qualities to try at the start.
const MAX_CHOICES: usize = 3;
/// The playlist may briefly be an older copy; further back than this, the station started over.
const MAX_STALE: u64 = 3;

pub struct Downloader {
    client: Client,
    playlist: Url,
    tx: SyncSender<Result<Piece, String>>,
    /// Nobody is listening any more.
    closed: Arc<AtomicBool>,
    unpacker: Unpacker,
    init: Option<(Resource, Arc<Vec<u8>>)>,
}

/// Loads the first quality that works.
pub fn first_working(client: &Client, choices: Vec<Url>) -> Result<(Url, Media), String> {
    let mut error = None;
    for url in choices.into_iter().take(MAX_CHOICES) {
        match load(client, &url) {
            Ok(found) => return Ok(found),
            Err(e) => {
                log::warn!("HLS playlist failed: {e}");
                error.get_or_insert(e);
            }
        }
    }
    Err(error.unwrap_or_else(|| "The station's playlist has no stream address".into()))
}

/// The pieces, and the address after redirects, which their links are relative to.
fn load(client: &Client, url: &Url) -> Result<(Url, Media), String> {
    let response = get(client, url, None)?;
    let base = response.url().clone();
    let text = read(response, MAX_PLAYLIST_BYTES).map_err(|e| format!("Can't read the playlist: {e}"))?;
    match playlist::parse(&String::from_utf8_lossy(&text), &base)? {
        Playlist::Media(media) => Ok((base, media)),
        Playlist::Master(_) => Err("The station's playlist points to too many other playlists".into()),
    }
}

fn get(client: &Client, url: &Url, range: Option<(u64, u64)>) -> Result<Response, String> {
    let mut request = client.get(url.clone());
    if let Some((at, len)) = range {
        request = request.header(RANGE, format!("bytes={at}-{}", (at + len).saturating_sub(1)));
    }
    request
        .send()
        .and_then(Response::error_for_status)
        .map_err(|e| format!("Can't connect to the station: {}", without_url(&e)))
}

fn read(response: Response, limit: u64) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    response.take(limit + 1).read_to_end(&mut data).map_err(|e| e.to_string())?;
    if data.len() as u64 > limit { Err("too large".into()) } else { Ok(data) }
}

fn fetch(client: &Client, source: &Resource) -> Result<Vec<u8>, String> {
    let response = get(client, &source.url, source.range)?;
    let partial = response.status() == StatusCode::PARTIAL_CONTENT;
    let mut data = read(response, MAX_PIECE_BYTES).map_err(|e| format!("Can't connect to the station: {e}"))?;
    if let Some((at, len)) = source.range.filter(|_| !partial) {
        // The server ignored the range and sent the whole file.
        let end = (at + len).min(data.len() as u64);
        data = data.get(at as usize..end as usize).unwrap_or(&[]).to_vec();
    }
    Ok(data)
}

impl Downloader {
    pub fn new(client: Client, playlist: Url, tx: SyncSender<Result<Piece, String>>, closed: Arc<AtomicBool>) -> Self {
        Self { client, playlist, tx, closed, unpacker: Unpacker::default(), init: None }
    }

    /// Runs until the stream ends or breaks, or nobody listens any more.
    pub fn run(mut self, media: Media) {
        if let Err(e) = self.follow(media) {
            let _ = self.tx.send(Err(e));
        }
    }

    fn follow(&mut self, mut media: Media) -> Result<(), String> {
        let mut loaded = Instant::now();
        let mut next = 0;
        let mut started = false;
        let mut last_new = Instant::now();
        let mut missing = 0;
        loop {
            if !started && !media.segments.is_empty() {
                next = media.start_seq();
                started = true;
            }
            let mut found = false;
            let from = next;
            for segment in media.segments.iter().filter(|s| s.seq >= from) {
                found = true;
                if segment.seq > next || segment.discontinuity {
                    self.unpacker.interrupt();
                }
                next = segment.seq + 1;
                match self.piece(segment) {
                    // This waits while there is enough ahead.
                    Ok(piece) => {
                        missing = 0;
                        if self.tx.send(Ok(piece)).is_err() {
                            return Ok(());
                        }
                    }
                    Err(e) => {
                        log::warn!("HLS piece {} skipped: {e}", segment.seq);
                        self.unpacker.interrupt();
                        missing += 1;
                        if missing >= MAX_MISSING {
                            return Err(e);
                        }
                    }
                }
                if self.closed.load(Ordering::Relaxed) {
                    return Ok(());
                }
                // By now the rest of the list may be out of date.
                if !media.ended && loaded.elapsed() > media.target {
                    break;
                }
            }
            let last = media.segments.last().map_or(0, |s| s.seq);
            if media.ended && (next > last || media.segments.is_empty()) {
                return Ok(());
            }
            if found {
                last_new = Instant::now();
            } else if last + MAX_STALE < next && !media.segments.is_empty() {
                log::warn!("HLS stream started over");
                next = media.start_seq();
                self.unpacker.interrupt();
                continue;
            } else if last_new.elapsed() > (media.target * 3).max(Duration::from_secs(12)) {
                return Err("The station stopped sending audio".into());
            }
            // A new piece is due after the target duration; if it's late, look twice as often.
            let pause = if found { media.target } else { media.target / 2 };
            if !self.wait(pause.saturating_sub(loaded.elapsed())) {
                return Ok(());
            }
            loaded = Instant::now();
            match load(&self.client, &self.playlist) {
                Ok((_, newer)) => media = newer,
                Err(e) => log::warn!("HLS playlist failed: {e}"),
            }
        }
    }

    fn piece(&mut self, segment: &Segment) -> Result<Piece, String> {
        if segment.gap {
            return Err("The stream has no audio".into());
        }
        let init = segment.init.as_ref().map(|source| self.init(source)).transpose()?;
        let data = self.fetch(&segment.source)?;
        self.unpacker.unpack(data, init.as_ref(), segment.source.url.path(), segment.secs)
    }

    /// The MP4 headers, loaded once for all the pieces that share them.
    fn init(&mut self, source: &Resource) -> Result<Arc<Vec<u8>>, String> {
        if let Some((_, data)) = self.init.as_ref().filter(|(known, _)| known == source) {
            return Ok(data.clone());
        }
        let data = Arc::new(self.fetch(source)?);
        self.init = Some((source.clone(), data.clone()));
        Ok(data)
    }

    fn fetch(&self, source: &Resource) -> Result<Vec<u8>, String> {
        for pause in PIECE_RETRIES {
            match fetch(&self.client, source) {
                Ok(data) => return Ok(data),
                Err(e) => log::warn!("HLS piece failed, trying again: {e}"),
            }
            if !self.wait(pause) {
                break;
            }
        }
        fetch(&self.client, source)
    }

    /// False if nobody listens any more.
    fn wait(&self, pause: Duration) -> bool {
        let until = Instant::now() + pause;
        while !self.closed.load(Ordering::Relaxed) {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            std::thread::sleep(left.min(Duration::from_millis(100)));
        }
        false
    }
}
