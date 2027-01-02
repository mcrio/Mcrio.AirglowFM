//! Plays from a local server that behaves like an HLS station.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicU32;
use std::thread;
use std::time::Duration;

use super::*;
use crate::audio::source;

/// What the server answers for a path: content type and body. None: not found.
type Answer = Option<(&'static str, Vec<u8>)>;

/// Serves `answer(path, nth request for it)`. Returns the address and the paths asked for.
fn serve(answer: impl Fn(&str, u32) -> Answer + Send + Sync + 'static) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    let answer = Arc::new(answer);
    thread::spawn(move || {
        for mut conn in listener.incoming().flatten() {
            let (answer, log) = (answer.clone(), log.clone());
            thread::spawn(move || {
                let mut reader = BufReader::new(conn.try_clone().unwrap());
                let mut request = String::new();
                reader.read_line(&mut request).unwrap();
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                    line.clear();
                }
                let path = request.split(' ').nth(1).unwrap_or("").to_string();
                let nth = {
                    let mut log = log.lock().unwrap();
                    log.push(path.clone());
                    log.iter().filter(|p| **p == path).count() as u32
                };
                let (status, kind, body) = match answer(&path, nth) {
                    Some((kind, body)) => ("200 OK", kind, body),
                    None => ("404 Not Found", "text/html", b"<html></html>".to_vec()),
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = conn.write_all(head.as_bytes()).and_then(|_| conn.write_all(&body));
            });
        }
    });
    (format!("http://{addr}/live.m3u8"), asked)
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn playlist(text: &str) -> Answer {
    Some(("application/vnd.apple.mpegurl", format!("#EXTM3U\n#EXT-X-TARGETDURATION:1\n{text}").into_bytes()))
}

fn client() -> Client {
    Client::builder().no_proxy().timeout(Duration::from_secs(5)).build().unwrap()
}

/// All the audio data up to the end of the first section, and the titles.
fn read_all(url: &str) -> (Result<Vec<u8>, String>, StreamInfo, Vec<String>) {
    let titles = Arc::new(Mutex::new(Vec::new()));
    let seen = titles.clone();
    let (mut reader, info) = source::open_stream(&client(), url, None, move |t| seen.lock().unwrap().push(t)).unwrap();
    let mut data = Vec::new();
    let result = reader.read_to_end(&mut data).map_err(|e| e.to_string());
    let titles = titles.lock().unwrap().clone();
    (result.map(|_| data), info, titles)
}

/// The station's four pieces of 2 s each, in this container.
fn whole_list(ext: &str, init: &str) -> String {
    let pieces: String = (0..4).map(|n| format!("#EXTINF:2,\ntone{n}.{ext}\n")).collect();
    format!("{init}{pieces}#EXT-X-ENDLIST\n")
}

fn files(path: &str) -> Answer {
    Some(("application/octet-stream", fixture(&format!("hls{path}"))))
}

/// Decodes everything and returns codec and seconds of sound.
fn decode_all(url: &str) -> (Vec<String>, f32, Vec<String>) {
    crate::audio::decode::tests::play_to_end(url)
}

#[test]
fn plays_mpeg_ts_through_a_master_playlist() {
    let (url, asked) = serve(|path, _| match path {
        "/live.m3u8" => Some((
            "application/x-mpegURL",
            b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=90000\ngone.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=40000\nlow.m3u8\n"
                .to_vec(),
        )),
        "/low.m3u8" => playlist(&whole_list("ts", "")),
        "/gone.m3u8" => None,
        _ => files(path),
    });
    let (codecs, secs, _) = decode_all(&url);
    assert_eq!(codecs, ["AAC"]);
    assert!((7.9..8.1).contains(&secs), "{secs} s of sound");
    assert_eq!(asked.lock().unwrap()[..3], ["/live.m3u8", "/gone.m3u8", "/low.m3u8"]);
}

#[test]
fn plays_mp4_and_loads_its_headers_once() {
    let (url, asked) = serve(|path, _| match path {
        "/live.m3u8" => playlist(&whole_list("m4s", "#EXT-X-MAP:URI=\"init.mp4\"\n")),
        _ => files(path),
    });
    let (codecs, secs, _) = decode_all(&url);
    assert_eq!(codecs, ["AAC"]);
    assert!((7.9..8.1).contains(&secs), "{secs} s of sound");
    assert_eq!(asked.lock().unwrap().iter().filter(|p| *p == "/init.mp4").count(), 1);
}

/// The timestamps jump back at the second run through the same pieces.
#[test]
fn mp4_goes_on_after_a_discontinuity() {
    let (url, _) = serve(|path, _| match path {
        "/live.m3u8" => {
            let run = "#EXTINF:2,\ntone2.m4s\n#EXTINF:2,\ntone3.m4s\n#EXT-X-DISCONTINUITY\n#EXTINF:2,\ntone0.m4s\n";
            playlist(&format!("#EXT-X-MAP:URI=\"init.mp4\"\n{run}#EXT-X-ENDLIST\n"))
        }
        _ => files(path),
    });
    let (codecs, secs, _) = decode_all(&url);
    assert_eq!(codecs, ["AAC"], "announced once");
    assert!((5.8..6.2).contains(&secs), "{secs} s of sound");
}

/// Plain MP3 pieces, then an advert in AAC at another sample rate.
#[test]
fn plays_on_through_a_format_change() {
    let (url, _) = serve(|path, _| match path {
        "/live.m3u8" => playlist("#EXTINF:3,\na.mp3\n#EXT-X-DISCONTINUITY\n#EXTINF:3,\nb.aac\n#EXT-X-ENDLIST\n"),
        "/a.mp3" => {
            let tag = id3::tests::tag(&[("TPE1", "Artist"), ("TIT2", "Song")]);
            Some(("audio/mpeg", [tag, fixture("tone-44k.mp3")].concat()))
        }
        _ => Some(("audio/aac", [id3::tests::tag(&[("TIT2", "Advert")]), fixture("tone-48k.aac")].concat())),
    });
    let (codecs, secs, titles) = decode_all(&url);
    assert_eq!(codecs, ["MP3", "AAC"]);
    assert_eq!(titles, ["Artist - Song", "Advert"]);
    assert!((5.8..6.3).contains(&secs), "{secs} s of sound");
}

/// A live list of three pieces that moves on by one each time it is asked for.
fn live(nth: u32, first: u32, last: u32) -> String {
    let from = (first + nth - 1).min(last);
    let pieces: String = (from..from + 3).map(|n| format!("#EXTINF:1,\n{n}.aac\n")).collect();
    format!("#EXT-X-MEDIA-SEQUENCE:{from}\n{pieces}")
}

/// An ADTS frame whose content is its piece's number.
fn frame(n: u8) -> Vec<u8> {
    let mut frame = vec![0xff, 0xf1, 0x4c, 0x80, 0x01, 0xff, 0xfc];
    frame.resize(15, n);
    frame
}

fn numbered(path: &str) -> Answer {
    let n: u8 = path.trim_matches(|c: char| !c.is_ascii_digit()).parse().ok()?;
    Some(("audio/aac", frame(n)))
}

fn numbers(data: &[u8]) -> Vec<u8> {
    data.chunks(15).map(|frame| frame[14]).collect()
}

/// Retries a piece that comes late, skips a missing one, and gives up when nothing new appears.
#[test]
fn follows_a_live_stream() {
    let (url, asked) = serve(|path, nth| match path {
        "/live.m3u8" if nth == 2 => None,
        "/live.m3u8" => playlist(&live(nth, 10, 15)),
        "/12.aac" if nth == 1 => None,
        "/14.aac" => None,
        _ => numbered(path),
    });
    let titles = |_| {};
    let (mut reader, _) = source::open_stream(&client(), &url, None, titles).unwrap();
    let mut data = vec![0; 15 * 7];
    reader.read_exact(&mut data).unwrap();
    assert_eq!(numbers(&data), [10, 11, 12, 13, 15, 16, 17]);
    let error = reader.read(&mut [0; 15]).unwrap_err();
    assert_eq!(error.to_string(), "The station stopped sending audio");
    let asked = asked.lock().unwrap();
    assert_eq!(asked.iter().filter(|p| *p == "/14.aac").count(), 3);
    assert_eq!(asked.iter().filter(|p| *p == "/12.aac").count(), 2);
}

/// A station that lets listeners go back for hours lists all of it.
#[test]
fn starts_near_the_end_of_a_very_long_list() {
    let pieces: String = (1..=12_000).map(|n| format!("#EXTINF:1,\n{}.aac?piece={n:08}\n", n % 250)).collect();
    let (url, _) = serve(move |path, _| match path {
        "/live.m3u8" => playlist(&pieces),
        _ => numbered(path.split('?').next().unwrap()),
    });
    let (mut reader, _) = source::open_stream(&client(), &url, None, |_| {}).unwrap();
    let mut data = vec![0; 15];
    reader.read_exact(&mut data).unwrap();
    assert_eq!(numbers(&data), [(11_998 % 250) as u8]);
}

/// The station's encoder restarts and counts from the beginning again.
#[test]
fn follows_a_stream_that_starts_over() {
    let (url, _) = serve(|path, nth| match path {
        "/live.m3u8" if nth == 1 => playlist(&live(1, 50, 50)),
        "/live.m3u8" => playlist(&live(1, 1, 1)),
        _ => numbered(path),
    });
    let (mut reader, _) = source::open_stream(&client(), &url, None, |_| {}).unwrap();
    let mut data = vec![0; 15 * 6];
    reader.read_exact(&mut data).unwrap();
    assert_eq!(numbers(&data), [50, 51, 52, 1, 2, 3]);
}

#[test]
fn stops_downloading_when_nobody_listens() {
    let requests = Arc::new(AtomicU32::new(0));
    let count = requests.clone();
    let (url, _) = serve(move |path, nth| {
        count.fetch_add(1, Ordering::Relaxed);
        if path == "/live.m3u8" { playlist(&live(nth, 1, 200)) } else { numbered(path) }
    });
    let (reader, _) = source::open_stream(&client(), &url, None, |_| {}).unwrap();
    thread::sleep(Duration::from_millis(300));
    // Only a little is fetched ahead: one piece in use, one waiting, one in hand.
    let ahead = requests.load(Ordering::Relaxed);
    assert!(ahead <= 4, "{ahead} requests");
    drop(reader);
    thread::sleep(Duration::from_millis(300));
    let stopped = requests.load(Ordering::Relaxed);
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(requests.load(Ordering::Relaxed), stopped);
}

#[test]
fn reports_a_station_that_does_not_work() {
    let open = |url: &str, deadline| source::open_stream(&client(), url, deadline, |_| {}).err().unwrap();
    let (url, _) = serve(|path, _| if path == "/live.m3u8" { playlist("#EXTINF:1,\na.ts\n") } else { None });
    let limit = Instant::now() + Duration::from_millis(500);
    assert_eq!(open(&url, Some(limit)), "Can't connect to the station: timed out");
    let (url, _) = serve(|path, _| match path {
        "/live.m3u8" => playlist("#EXTINF:1,\na.ts\n#EXTINF:1,\nb.ts\n#EXTINF:1,\nc.ts\n"),
        _ => Some(("text/html", b"<html></html>".to_vec())),
    });
    assert_eq!(open(&url, None), "Unrecognised stream format");
}

/// One MPEG-TS packet; short payloads are padded with an adaptation field.
fn packet(pid: u16, starts: bool, payload: &[u8]) -> Vec<u8> {
    let mut p = vec![0x47, (pid >> 8) as u8 | if starts { 0x40 } else { 0 }, pid as u8, 0x10];
    let room = 184 - payload.len();
    if room > 0 {
        p[3] = 0x30;
        p.push(room as u8 - 1);
        if room > 1 {
            p.push(0);
            p.resize(4 + room, 0xff);
        }
    }
    p.extend_from_slice(payload);
    p
}

fn packets(pid: u16, data: &[u8]) -> Vec<u8> {
    let pes = [&[0, 0, 1, 0xc0, 0, 0, 0x80, 0, 0], data].concat();
    pes.chunks(184).enumerate().flat_map(|(i, chunk)| packet(pid, i == 0, chunk)).collect()
}

fn table(id: u8, body: &[u8]) -> Vec<u8> {
    let len = body.len() + 9;
    [&[0, id, 0xb0, len as u8, 0, 1, 0xc1, 0, 0], body, &[0; 4]].concat()
}

/// Titles come in a stream of their own, next to one of a kind nobody knows.
#[test]
fn reads_titles_from_mpeg_ts() {
    let audio = fixture("tone-48k.aac");
    let (first, second) = audio.split_at(5000);
    let tables = [
        packet(0, true, &table(0, &[0, 1, 0xe1, 0])),
        packet(
            0x100,
            true,
            &table(2, &[0xe1, 1, 0xf0, 0, 0xfe, 0xe1, 9, 0xf0, 0, 0x15, 0xe1, 2, 0xf0, 0, 0x0f, 0xe1, 1, 0xf0, 0]),
        ),
    ]
    .concat();
    let song = |title: &str| packets(0x102, &id3::tests::tag(&[("TPE1", &"Artist ".repeat(40)), ("TIT2", title)]));
    // A frame runs from one piece into the next, which has no tables and repeats the title.
    let a = [tables, packets(0x109, b"?"), packet(0x1ff, true, b"?"), song("One"), packets(0x101, first)].concat();
    let b = [song("One"), packets(0x101, &second[..100]), song("Two"), packets(0x101, &second[100..])].concat();
    let (url, _) = serve(move |path, _| match path {
        "/live.m3u8" => playlist("#EXTINF:1,\na.ts\n#EXTINF:1,\nb.ts\n#EXT-X-ENDLIST\n"),
        "/a.ts" => Some(("video/mp2t", a.clone())),
        _ => Some(("video/mp2t", b.clone())),
    });
    let (data, info, titles) = read_all(&url);
    assert!(data.unwrap() == audio, "the audio changed");
    assert_eq!(info.content_type.as_deref(), Some("audio/aac"));
    let ends: Vec<_> = titles.iter().map(|t| t.rsplit(' ').next().unwrap()).collect();
    assert_eq!(ends, ["One", "Two"]);
}
