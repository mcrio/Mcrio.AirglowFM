//! Takes the audio and the song titles out of MPEG-TS, the container most HLS stations use.
//!
//! Written for this one job instead of using a general parser, so that whatever else a station puts
//! in the stream (video, adverts' markers, private data) or sends broken is skipped, not an error.

use super::id3;

const PACKET: usize = 188;
const SYNC: u8 = 0x47;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Codec {
    Aac,
    Mpeg,
}

pub struct Output {
    pub codec: Codec,
    pub audio: Vec<u8>,
    /// With their positions in `audio`.
    pub titles: Vec<(usize, String)>,
}

/// Keeps what it learned from one piece to the next: audio frames may run across the border.
#[derive(Default)]
pub struct Demuxer {
    pmt_pid: Option<u16>,
    /// The program map table read so far; it may be split over packets.
    pmt: Vec<u8>,
    audio: Option<(u16, Codec)>,
    id3_pid: Option<u16>,
    /// The tag being collected and its position in the audio.
    tag: Option<(usize, Vec<u8>)>,
}

pub fn is_ts(data: &[u8]) -> bool {
    data.first() == Some(&SYNC) && data.get(PACKET).is_none_or(|&b| b == SYNC)
}

impl Demuxer {
    pub fn unpack(&mut self, data: &[u8]) -> Result<Output, String> {
        let (mut audio, mut titles) = (Vec::new(), Vec::new());
        let mut at = 0;
        while let Some(packet) = data.get(at..at + PACKET) {
            if packet[0] != SYNC {
                at += 1;
                continue;
            }
            at += PACKET;
            self.packet(packet, &mut audio, &mut titles);
        }
        self.finish_tag(&mut titles);
        let Some((_, codec)) = self.audio.filter(|_| !audio.is_empty()) else {
            return Err("The stream has no audio".into());
        };
        Ok(Output { codec, audio, titles })
    }

    fn packet(&mut self, packet: &[u8], audio: &mut Vec<u8>, titles: &mut Vec<(usize, String)>) {
        let damaged = packet[1] & 0x80 != 0;
        let starts = packet[1] & 0x40 != 0;
        let pid = u16::from_be_bytes([packet[1] & 0x1f, packet[2]]);
        let scrambled = packet[3] & 0xc0 != 0;
        let has_payload = packet[3] & 0x10 != 0;
        let adaptation = if packet[3] & 0x20 != 0 { 1 + usize::from(packet[4]) } else { 0 };
        let Some(payload) = packet.get(4 + adaptation..).filter(|_| has_payload && !damaged && !scrambled) else {
            return;
        };
        if pid == 0 {
            if let Some(pid) = starts.then(|| section(payload)).flatten().and_then(first_program) {
                self.pmt_pid = Some(pid);
            }
        } else if Some(pid) == self.pmt_pid {
            if starts {
                self.pmt = section(payload).unwrap_or(&[]).to_vec();
            } else {
                self.pmt.extend_from_slice(payload);
            }
            self.read_pmt();
        } else if self.audio.is_some_and(|(audio, _)| audio == pid) {
            audio.extend_from_slice(if starts { pes_body(payload) } else { payload });
        } else if Some(pid) == self.id3_pid {
            if starts {
                self.finish_tag(titles);
                self.tag = Some((audio.len(), pes_body(payload).to_vec()));
            } else if let Some((_, tag)) = &mut self.tag {
                tag.extend_from_slice(payload);
            }
        }
    }

    fn finish_tag(&mut self, titles: &mut Vec<(usize, String)>) {
        if let Some((at, tag)) = self.tag.take() {
            titles.extend(id3::title(&tag).map(|title| (at, title)));
        }
    }

    /// Finds the audio and the ID3 stream once the whole table has arrived.
    fn read_pmt(&mut self) {
        let Some(table) = whole_section(&self.pmt).filter(|t| t[0] == 2 && t.len() > 16) else { return };
        let length = |at: usize| usize::from(u16::from_be_bytes([table[at] & 0x0f, table[at + 1]]));
        // The last 4 bytes are a checksum.
        let end = table.len() - 4;
        let mut at = 12 + length(10);
        let (mut audio, mut id3_pid) = (None, None);
        while at + 5 <= end {
            let pid = u16::from_be_bytes([table[at + 1] & 0x1f, table[at + 2]]);
            match table[at] {
                0x0f => audio = audio.or(Some((pid, Codec::Aac))),
                0x03 | 0x04 => audio = audio.or(Some((pid, Codec::Mpeg))),
                0x15 => id3_pid = id3_pid.or(Some(pid)),
                _ => {}
            }
            at += 5 + length(at + 3);
        }
        self.audio = audio;
        self.id3_pid = id3_pid;
        self.pmt.clear();
    }
}

/// The table in a packet, after the pointer that says where it starts.
fn section(payload: &[u8]) -> Option<&[u8]> {
    payload.get(1 + usize::from(*payload.first()?)..)
}

fn whole_section(data: &[u8]) -> Option<&[u8]> {
    let len = usize::from(u16::from_be_bytes([data.get(1)? & 0x0f, *data.get(2)?]));
    data.get(..3 + len)
}

/// Where to find the program map table, from the program association table.
fn first_program(section: &[u8]) -> Option<u16> {
    let table = whole_section(section).filter(|t| t[0] == 0 && t.len() >= 12)?;
    let mut programs = table[8..table.len() - 4].chunks_exact(4);
    // Program 0 is network information.
    programs.find(|p| p[..2] != [0, 0]).map(|p| u16::from_be_bytes([p[2] & 0x1f, p[3]]))
}

/// The data after a packetized stream's header.
fn pes_body(payload: &[u8]) -> &[u8] {
    if !payload.starts_with(&[0, 0, 1]) {
        return &[];
    }
    payload.get(8).and_then(|&len| payload.get(9 + usize::from(len)..)).unwrap_or(&[])
}
