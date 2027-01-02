//! Turns a downloaded piece into plain audio data for the demuxers we have.

use std::sync::Arc;

use super::{id3, ts};

/// The MP4 demuxer remembers every piece it has read, so it starts afresh after this many (at 6 s a
/// piece, about every 20 minutes). The sound goes on without a gap.
const MAX_MP4_PIECES: u32 = 200;

pub struct Piece {
    pub format: Format,
    pub data: Vec<u8>,
    pub titles: Vec<(usize, String)>,
    /// The demuxer has to start afresh here.
    pub restart: bool,
    pub secs: f32,
}

/// What the audio data is, with what a demuxer can't see change. None: couldn't tell.
#[derive(Clone, Debug)]
pub enum Format {
    /// ADTS frames, with the header bits for profile, sample rate and channels.
    Aac(Option<[u8; 2]>),
    /// MP3 frames, with the header bits for version, layer and sample rate.
    Mpeg(Option<[u8; 2]>),
    /// MP4 fragments, with the headers that go before them.
    Mp4(Arc<Vec<u8>>),
}

impl Format {
    pub fn content_type(&self) -> &'static str {
        match self {
            Self::Aac(_) => "audio/aac",
            Self::Mpeg(_) => "audio/mpeg",
            Self::Mp4(_) => "audio/mp4",
        }
    }

    /// Whether one demuxer can read both.
    pub fn continues_as(&self, next: &Self) -> bool {
        let same = |a: &Option<[u8; 2]>, b: &Option<[u8; 2]>| a.is_none() || b.is_none() || a == b;
        match (self, next) {
            (Self::Aac(a), Self::Aac(b)) | (Self::Mpeg(a), Self::Mpeg(b)) => same(a, b),
            (Self::Mp4(a), Self::Mp4(b)) => a == b,
            _ => false,
        }
    }
}

impl Piece {
    /// Measured, because playlists give the peak with the container included. Close to a usual
    /// bitrate means that one.
    pub fn bitrate_kbps(&self) -> Option<u32> {
        const USUAL: [u32; 14] = [24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 256, 320];
        if self.secs <= 0.0 {
            return None;
        }
        let measured = self.data.len() as f32 * 8.0 / 1000.0 / self.secs;
        let off = |kbps: u32| (measured - kbps as f32).abs();
        let usual = USUAL.into_iter().min_by(|&a, &b| off(a).total_cmp(&off(b)))?;
        Some(if off(usual) <= usual as f32 * 0.1 { usual } else { measured.round() as u32 })
    }
}

#[derive(Default)]
pub struct Unpacker {
    ts: ts::Demuxer,
    mp4_pieces: u32,
    /// Pieces are missing, or the station changed something, before the next one.
    broken: bool,
}

impl Unpacker {
    /// The next piece doesn't follow on from the last.
    pub fn interrupt(&mut self) {
        self.ts = ts::Demuxer::default();
        self.broken = true;
    }

    /// `name` is the path of the piece's link, for audio that doesn't say what it is.
    pub fn unpack(
        &mut self,
        data: Vec<u8>,
        init: Option<&Arc<Vec<u8>>>,
        name: &str,
        secs: f32,
    ) -> Result<Piece, String> {
        let broken = std::mem::take(&mut self.broken);
        if ts::is_ts(&data) {
            let ts::Output { codec, audio, titles } = self.ts.unpack(&data)?;
            let format = match codec {
                ts::Codec::Aac => Format::Aac(adts_config(&audio)),
                ts::Codec::Mpeg => Format::Mpeg(mpeg_config(&audio)),
            };
            return Ok(Piece { format, data: audio, titles, restart: false, secs });
        }
        if let Some(init) = init {
            if !is_mp4(&data) {
                return Err("Unrecognised stream format".into());
            }
            self.mp4_pieces += 1;
            let restart = broken || self.mp4_pieces > MAX_MP4_PIECES;
            if restart {
                self.mp4_pieces = 1;
            }
            let titles = mp4_title(&data).map(|title| (0, title)).into_iter().collect();
            return Ok(Piece { format: Format::Mp4(init.clone()), data, titles, restart, secs });
        }
        // Plain frames, after ID3 tags with the time and maybe the song.
        let mut data = data;
        let mut titles = Vec::new();
        while let Some(len) = id3::tag_len(&data) {
            titles.extend(id3::title(&data).map(|title| (0, title)));
            data.drain(..len.min(data.len()));
        }
        let name = name.to_ascii_lowercase();
        let format = if let Some(config) = adts_config(&data) {
            Format::Aac(Some(config))
        } else if let Some(config) = mpeg_config(&data) {
            Format::Mpeg(Some(config))
        } else if name.ends_with(".aac") && !data.is_empty() {
            Format::Aac(None)
        } else if name.ends_with(".mp3") && !data.is_empty() {
            Format::Mpeg(None)
        } else {
            return Err("Unrecognised stream format".into());
        };
        Ok(Piece { format, data, titles, restart: false, secs })
    }
}

/// The unchanging header bits of the first ADTS frame that another one (or the end) follows.
fn adts_config(data: &[u8]) -> Option<[u8; 2]> {
    let is_frame = |at: usize| data.get(at..at + 2).is_some_and(|b| b[0] == 0xff && b[1] & 0xf6 == 0xf0);
    (0..data.len().saturating_sub(7)).filter(|&at| is_frame(at)).find_map(|at| {
        let h = &data[at..at + 7];
        let len = usize::from(h[3] & 3) << 11 | usize::from(h[4]) << 3 | usize::from(h[5]) >> 5;
        let next = at + len;
        (len > 7 && (is_frame(next) || next == data.len())).then_some([h[2] & 0xfd, h[3] & 0xc0])
    })
}

/// The same for MP3, only if a frame starts right away.
fn mpeg_config(data: &[u8]) -> Option<[u8; 2]> {
    let h = data.get(..4)?;
    let layer = h[1] & 0x06;
    (h[0] == 0xff && h[1] & 0xe0 == 0xe0 && layer != 0 && h[2] & 0xf0 != 0xf0).then_some([h[1] & 0xfe, h[2] & 0x0c])
}

/// The top-level boxes of an MP4 file: type and content.
fn boxes(mut data: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    std::iter::from_fn(move || {
        let size = u32::from_be_bytes(data.get(..4)?.try_into().ok()?) as usize;
        let kind = data.get(4..8)?;
        // 0: up to the end. 1: a 64-bit size, which no piece needs.
        let end = if size == 0 { data.len() } else { size };
        let body = data.get(8..end)?;
        data = &data[end..];
        Some((kind, body))
    })
}

fn is_mp4(data: &[u8]) -> bool {
    boxes(data).any(|(kind, _)| kind == b"moof")
}

/// From an event box, which wraps an ID3 tag.
fn mp4_title(data: &[u8]) -> Option<String> {
    boxes(data)
        .filter(|(kind, _)| kind == b"emsg")
        .find_map(|(_, body)| id3::title(&body[body.windows(3).position(|w| w == b"ID3")?..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitrate_snaps_to_usual_values() {
        let piece = |bytes: usize, secs: f32| Piece {
            format: Format::Aac(None),
            data: vec![0; bytes],
            titles: vec![],
            restart: false,
            secs,
        };
        assert_eq!(piece(74_000, 6.0).bitrate_kbps(), Some(96));
        assert_eq!(piece(600_000, 6.0).bitrate_kbps(), Some(800));
        assert_eq!(piece(1000, 0.0).bitrate_kbps(), None);
    }

    #[test]
    fn rejects_what_is_not_audio() {
        let mut unpacker = Unpacker::default();
        assert!(unpacker.unpack(b"<html>Not found</html>".to_vec(), None, "/a.ts", 6.0).is_err());
        assert!(unpacker.unpack(vec![], None, "/a.aac", 6.0).is_err());
        assert!(unpacker.unpack(vec![0x47; 1880], None, "/a.ts", 6.0).is_err());
        let init = Arc::new(vec![]);
        assert!(unpacker.unpack(b"<html>Not found</html>".to_vec(), Some(&init), "/a.m4s", 6.0).is_err());
    }

    #[test]
    fn finds_titles_in_mp4_events() {
        let tag = id3::tests::tag(&[("TPE1", "Artist"), ("TIT2", "Song")]);
        let mut event = ((8 + 20 + tag.len()) as u32).to_be_bytes().to_vec();
        event.extend_from_slice(b"emsg");
        event.extend_from_slice(&[0; 20]);
        event.extend_from_slice(&tag);
        let data = [b"\0\0\0\x08styp".to_vec(), event, b"\0\0\0\x08moof".to_vec()].concat();
        assert!(is_mp4(&data));
        assert_eq!(mp4_title(&data).as_deref(), Some("Artist - Song"));
    }
}
