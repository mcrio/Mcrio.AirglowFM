//! Reading HLS playlists: which quality to play and which pieces there are.
//!
//! Lenient on purpose: real stations' playlists are often a little off, and only a few tags matter here.

use std::time::Duration;

use reqwest::Url;

/// The best quality up to this is played. Above it are lossless and video streams, which need many
/// times the data.
const MAX_BITRATE: i64 = 400_000;
/// A live stream starts this many pieces before its end, as the HLS standard asks, so there is
/// something to download ahead.
const LIVE_START: usize = 3;

pub enum Playlist {
    /// Playlists of the same station in different qualities, the one to play first.
    Master(Vec<Url>),
    Media(Media),
}

/// The pieces available right now.
#[derive(Debug)]
pub struct Media {
    /// About how often a new piece appears.
    pub target: Duration,
    /// No more pieces will follow.
    pub ended: bool,
    pub segments: Vec<Segment>,
}

#[derive(Debug)]
pub struct Segment {
    /// Counts up over the whole life of the stream.
    pub seq: u64,
    pub source: Resource,
    pub secs: f32,
    /// Timestamps, and maybe the format, start over here.
    pub discontinuity: bool,
    /// The station says it has no audio for this piece.
    pub gap: bool,
    /// The headers an MP4 piece needs.
    pub init: Option<Resource>,
}

/// A file, or a part of one.
#[derive(Clone, Debug, PartialEq)]
pub struct Resource {
    pub url: Url,
    /// First byte and length.
    pub range: Option<(u64, u64)>,
}

impl Media {
    /// Where to start listening.
    pub fn start_seq(&self) -> u64 {
        let skipped = if self.ended { 0 } else { self.segments.len().saturating_sub(LIVE_START) };
        self.segments.get(skipped).map_or(0, |s| s.seq)
    }
}

pub fn parse(text: &str, base: &Url) -> Result<Playlist, String> {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    if !text.starts_with("#EXTM3U") {
        return Err("Can't read the playlist: unknown format".into());
    }
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if !lines.iter().any(|l| l.starts_with("#EXT-X-STREAM-INF:")) {
        return media(&lines, base).map(Playlist::Media);
    }
    let choices = choices(&lines, base);
    if choices.is_empty() {
        return Err("The station's playlist has no stream address".into());
    }
    Ok(Playlist::Master(choices))
}

/// A tag's attribute, as in `NAME=value` or `NAME="quoted, value"`.
fn attribute<'a>(attributes: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = attributes;
    loop {
        let (key, after) = rest.split_once('=')?;
        let (value, next) = match after.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"')?,
            None => after.split_at(after.find(',').unwrap_or(after.len())),
        };
        if key.trim_matches([',', ' ']) == name {
            return Some(value);
        }
        rest = next;
    }
}

/// Audio-only qualities from best to worst, then those over the limit and those with video.
fn choices(lines: &[&str], base: &Url) -> Vec<Url> {
    // The audio of a video stream may also come as a stream of its own, in a named group.
    let audio_in = |group: &str| {
        let in_group = |a: &&str| attribute(a, "TYPE") == Some("AUDIO") && attribute(a, "GROUP-ID") == Some(group);
        let all = || lines.iter().filter_map(|l| l.strip_prefix("#EXT-X-MEDIA:")).filter(in_group);
        let default = all().find(|a| attribute(a, "DEFAULT") == Some("YES") && attribute(a, "URI").is_some());
        default.and_then(|a| attribute(a, "URI")).or_else(|| all().find_map(|a| attribute(a, "URI")))
    };
    let mut found: Vec<((bool, bool, bool, i64), Url)> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let Some(variant) = line.strip_prefix("#EXT-X-STREAM-INF:") else { continue };
        let Some(link) = lines[i + 1..].iter().find(|l| !l.starts_with('#')) else { continue };
        let codecs = attribute(variant, "CODECS").unwrap_or("").to_ascii_lowercase();
        let separate = attribute(variant, "AUDIO").and_then(audio_in);
        let with_video = attribute(variant, "RESOLUTION").is_some() || codecs.split(',').any(|c| is_video(c.trim()));
        let Ok(url) = base.join(separate.unwrap_or(link)) else { continue };
        if found.iter().any(|(_, u)| *u == url) {
            continue;
        }
        let bandwidth = ["AVERAGE-BANDWIDTH", "BANDWIDTH"]
            .iter()
            .find_map(|name| attribute(variant, name)?.trim().parse::<i64>().ok())
            .unwrap_or(0);
        let video = with_video && separate.is_none();
        // With the audio apart, the bandwidth is mostly the video's and says little.
        let over = bandwidth > MAX_BITRATE && !(with_video && separate.is_some());
        let order = if over || video { bandwidth } else { -bandwidth };
        found.push(((!plays(&codecs), video, over, order), url));
    }
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, url)| url).collect()
}

fn is_video(codec: &str) -> bool {
    ["avc", "hvc", "hev", "dvh", "vp0", "vp8", "vp9", "av01", "mp4v"].iter().any(|v| codec.starts_with(v))
}

/// Whether we can decode the audio. Dolby (and DTS) and xHE-AAC are the ones we can't.
fn plays(codecs: &str) -> bool {
    !codecs.split(',').map(str::trim).any(|c| {
        c == "mp4a.40.42" || ["ac-3", "ec-3", "ac-4", "mp4a.a5", "mp4a.a6", "dts"].iter().any(|d| c.starts_with(d))
    })
}

fn media(lines: &[&str], base: &Url) -> Result<Media, String> {
    let join = |link: &str| base.join(link).map_err(|e| format!("Can't read the playlist: {e}"));
    let mut segments: Vec<Segment> = Vec::new();
    let (mut target, mut first_seq, mut ended) = (0.0, 0, false);
    // Given once, for all pieces up to the next one.
    let mut init = None;
    // About the next piece.
    let (mut secs, mut range, mut discontinuity, mut gap) = (0.0, None, false, false);
    for line in &lines[1..] {
        let (tag, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.trim();
        match tag {
            "#EXT-X-TARGETDURATION" => target = seconds(value),
            "#EXT-X-MEDIA-SEQUENCE" => first_seq = value.parse().unwrap_or(0).min(u64::MAX / 2),
            "#EXT-X-ENDLIST" => ended = true,
            "#EXTINF" => secs = seconds(value),
            "#EXT-X-BYTERANGE" => range = byte_range(value),
            "#EXT-X-DISCONTINUITY" => discontinuity = true,
            "#EXT-X-GAP" => gap = true,
            "#EXT-X-KEY" if attribute(value, "METHOD") != Some("NONE") => {
                return Err("This station's stream is encrypted, which Airglow FM doesn't support".into());
            }
            "#EXT-X-MAP" => {
                if let Some(link) = attribute(value, "URI") {
                    let range = attribute(value, "BYTERANGE").and_then(byte_range);
                    init = Some(Resource { url: join(link)?, range: range.map(|(len, at)| (at.unwrap_or(0), len)) });
                }
            }
            _ if line.starts_with('#') => {}
            _ => {
                let url = join(line)?;
                // A range without a start goes on where the last piece of the same file ended.
                let last = segments.last().map(|s| &s.source).filter(|s| s.url == url).and_then(|s| s.range);
                let after = last.map_or(0, |(at, len)| at + len);
                segments.push(Segment {
                    seq: first_seq + segments.len() as u64,
                    source: Resource { url, range: range.take().map(|(len, at)| (at.unwrap_or(after), len)) },
                    secs: std::mem::take(&mut secs),
                    discontinuity: std::mem::take(&mut discontinuity),
                    gap: std::mem::take(&mut gap),
                    init: init.clone(),
                });
            }
        }
    }
    if target <= 0.0 {
        target = segments.iter().map(|s| s.secs).fold(0.0, f32::max);
    }
    Ok(Media { target: Duration::from_secs_f32(target.clamp(1.0, 30.0)), ended, segments })
}

/// The number before an optional comma; 0 if there is none.
fn seconds(value: &str) -> f32 {
    let number = value.split(',').next().and_then(|s| s.trim().parse().ok());
    number.filter(|n: &f32| n.is_finite()).unwrap_or(0.0)
}

/// `length` or `length@start`.
fn byte_range(value: &str) -> Option<(u64, Option<u64>)> {
    let (len, at) = value.split_once('@').map_or((value, None), |(len, at)| (len, Some(at)));
    let at = at.and_then(|at| at.trim().parse().ok());
    // Far beyond any real file, so adding them up can't overflow.
    Some((len.trim().parse().ok()?, at)).filter(|(len, at)| *len < 1 << 40 && at.unwrap_or(0) < 1 << 40)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Url {
        Url::parse("https://radio.example/live/main.m3u8?token=1").unwrap()
    }

    fn master(text: &str) -> Vec<String> {
        match parse(text, &base()).unwrap() {
            Playlist::Master(urls) => urls.iter().map(|u| u.path().to_string()).collect(),
            Playlist::Media(_) => panic!("not a master playlist"),
        }
    }

    fn pieces(text: &str) -> Media {
        match parse(text, &base()).unwrap() {
            Playlist::Media(media) => media,
            Playlist::Master(_) => panic!("not a media playlist"),
        }
    }

    #[test]
    fn prefers_the_best_audio_we_can_play() {
        let list = "#EXTM3U\r\n\
            #EXT-X-STREAM-INF:BANDWIDTH=52800,CODECS=\"mp4a.40.5\"\r\nlow.m3u8\r\n\
            #EXT-X-STREAM-INF:BANDWIDTH=2000000,RESOLUTION=640x360,CODECS=\"avc1.4d401e,mp4a.40.2\"\r\nvideo.m3u8\r\n\
            #EXT-X-STREAM-INF:BANDWIDTH=339200,CODECS=\"mp4a.40.2\"\r\n/other/high.m3u8\r\n\
            #EXT-X-STREAM-INF:BANDWIDTH=900000,CODECS=\"fLaC\"\r\nlossless.m3u8\r\n\
            #EXT-X-STREAM-INF:BANDWIDTH=390000,CODECS=\"ec-3\"\r\ndolby.m3u8\r\n";
        let found = master(list);
        assert_eq!(
            found,
            ["/other/high.m3u8", "/live/low.m3u8", "/live/lossless.m3u8", "/live/video.m3u8", "/live/dolby.m3u8"]
        );
    }

    #[test]
    fn takes_the_separate_audio_of_a_video_stream() {
        let list = "#EXTM3U\n\
            #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"Other\",URI=\"other.m3u8\"\n\
            #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"Main\",DEFAULT=YES,URI=\"sound.m3u8\"\n\
            #EXT-X-STREAM-INF:BANDWIDTH=2000000,RESOLUTION=640x360,AUDIO=\"a\"\nvideo.m3u8\n";
        assert_eq!(master(list), ["/live/sound.m3u8"]);
    }

    #[test]
    fn reads_live_pieces() {
        let list = "\u{feff}#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:6\n#EXT-X-MEDIA-SEQUENCE:100\n\
            #EXTINF:5.9,Some title\na.ts\n#EXTINF:6,\nb.ts?x=1\n#EXT-X-DISCONTINUITY\n#EXTINF:6.0,\nc.ts\n\
            #EXT-X-GAP\n#EXTINF:6.0,\nhttps://cdn.example/d.ts\n";
        let media = pieces(list);
        assert_eq!((media.target, media.ended, media.start_seq()), (Duration::from_secs(6), false, 101));
        let seqs: Vec<_> = media.segments.iter().map(|s| (s.seq, s.discontinuity, s.gap)).collect();
        assert_eq!(seqs, [(100, false, false), (101, false, false), (102, true, false), (103, false, true)]);
        assert_eq!(media.segments[1].source.url.as_str(), "https://radio.example/live/b.ts?x=1");
        assert_eq!(media.segments[3].source.url.as_str(), "https://cdn.example/d.ts");
    }

    #[test]
    fn reads_parts_of_one_file() {
        let list = "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXT-X-MAP:URI=\"all.mp4\",BYTERANGE=\"700@0\"\n\
            #EXT-X-BYTERANGE:1000@700\n#EXTINF:6,\nall.mp4\n#EXT-X-BYTERANGE:500\n#EXTINF:6,\nall.mp4\n#EXT-X-ENDLIST\n";
        let media = pieces(list);
        assert_eq!((media.ended, media.start_seq()), (true, 0));
        let ranges: Vec<_> = media.segments.iter().map(|s| s.source.range).collect();
        assert_eq!(ranges, [Some((700, 1000)), Some((1700, 500))]);
        assert!(media.segments.iter().all(|s| s.init.as_ref().unwrap().range == Some((0, 700))));
    }

    #[test]
    fn rejects_encrypted_streams_only() {
        let list =
            |method: &str| format!("#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXT-X-KEY:METHOD={method}\n#EXTINF:6,\na.ts\n");
        assert!(parse(&list("NONE"), &base()).is_ok());
        let error = parse(&list("AES-128,URI=\"key\""), &base()).err().unwrap();
        assert!(error.starts_with("This station's stream is encrypted"), "{error}");
    }

    #[test]
    fn survives_odd_playlists() {
        for list in [
            "#EXTM3U\n#EXT-X-TARGETDURATION:6.5\n#EXTINF:6,\na.ts\n",
            "#EXTM3U\n#EXT-X-TARGETDURATION:\n#EXTINF:6\na.ts",
            "#EXTM3U\n\n#EXT-X-SOMETHING-NEW:A=1\n\n# a comment\n#EXTINF:6.000,title=\"x\",artist=\"y\"\na.ts\n",
            "#EXTM3U\n#EXT-X-TARGETDURATION:nan\n#EXT-X-MEDIA-SEQUENCE:18446744073709551615\n#EXTINF:6,\na.ts\n",
        ] {
            let media = pieces(list);
            assert_eq!((media.segments.len(), media.segments[0].secs), (1, 6.0), "{list}");
            assert!(media.target >= Duration::from_secs(1) && media.target <= Duration::from_secs(10), "{media:?}");
        }
        assert!(parse("<html>#EXT-X-</html>", &base()).is_err());
    }
}
