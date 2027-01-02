//! Song titles from ID3 tags, which is how HLS stations send them.

/// Length of the ID3 tag at the start of `data`, if there is one.
pub fn tag_len(data: &[u8]) -> Option<usize> {
    let head = data.get(..10).filter(|h| h.starts_with(b"ID3"))?;
    let footer = if head[5] & 0x10 != 0 { 10 } else { 0 };
    Some(10 + synchsafe(&head[6..10]) + footer)
}

/// "Artist - Title" from the tag at the start of `data`. Many tags carry only a timestamp.
pub fn title(data: &[u8]) -> Option<String> {
    let end = tag_len(data)?.min(data.len());
    let (version, flags) = (data[3], data[5]);
    if !(3..=4).contains(&version) {
        return None;
    }
    let size = |b: &[u8]| {
        if version == 4 { synchsafe(b) } else { b.iter().fold(0, |n, &b| n << 8 | usize::from(b)) }
    };
    let mut rest = &data[10..end];
    if flags & 0x40 != 0 {
        // The extended header's size includes itself only in version 4.
        let len = size(rest.get(..4)?) + if version == 4 { 0 } else { 4 };
        rest = rest.get(len..)?;
    }
    let (mut artist, mut title) = (None, None);
    while let Some(head) = rest.get(..10).filter(|h| h[0] != 0) {
        let Some(body) = size(&head[4..8]).checked_add(10).and_then(|end| rest.get(10..end)) else { break };
        match &head[..4] {
            b"TPE1" => artist = text(body),
            b"TIT2" => title = text(body),
            _ => {}
        }
        rest = &rest[10 + body.len()..];
    }
    Some(match (artist, title?) {
        (Some(artist), title) => format!("{artist} - {title}"),
        (None, title) => title,
    })
}

fn synchsafe(b: &[u8]) -> usize {
    b.iter().fold(0, |n, &b| n << 7 | usize::from(b & 0x7f))
}

/// A text frame: one byte for the encoding, then the text. None if it's blank.
fn text(body: &[u8]) -> Option<String> {
    let (&encoding, raw) = body.split_first()?;
    let utf16 = |raw: &[u8], big: bool| {
        let units = raw.chunks_exact(2).map(|c| [c[0], c[1]]);
        let units: Vec<u16> = units.map(|c| if big { u16::from_be_bytes(c) } else { u16::from_le_bytes(c) }).collect();
        String::from_utf16_lossy(&units)
    };
    let text = match encoding {
        0 => raw.iter().map(|&b| char::from(b)).collect(),
        1 if raw.starts_with(&[0xfe, 0xff]) => utf16(&raw[2..], true),
        1 => utf16(raw.strip_prefix(&[0xff, 0xfe]).unwrap_or(raw), false),
        2 => utf16(raw, true),
        _ => String::from_utf8_lossy(raw).into_owned(),
    };
    // Further values may follow after a zero.
    let text = text.split('\0').next().unwrap_or("").trim();
    (!text.is_empty()).then(|| text.to_string())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A version 2.4 tag with these text frames.
    pub fn tag(frames: &[(&str, &str)]) -> Vec<u8> {
        let mut body = Vec::new();
        for (id, text) in frames {
            body.extend_from_slice(id.as_bytes());
            body.extend_from_slice(&[0, 0, ((text.len() + 1) >> 7) as u8, ((text.len() + 1) & 0x7f) as u8, 0, 0, 3]);
            body.extend_from_slice(text.as_bytes());
        }
        let mut tag = b"ID3\x04\0\0\0\0".to_vec();
        tag.extend_from_slice(&[(body.len() >> 7) as u8, (body.len() & 0x7f) as u8]);
        [tag, body].concat()
    }

    #[test]
    fn reads_artist_and_title() {
        let data = tag(&[("TPE1", "Čačak Band"), ("TIT2", "Song")]);
        assert_eq!(tag_len(&data), Some(data.len()));
        assert_eq!(title(&data).as_deref(), Some("Čačak Band - Song"));
        assert_eq!(title(&tag(&[("TIT2", " A - B ")])).as_deref(), Some("A - B"));
    }

    #[test]
    fn reads_version_3_and_utf16() {
        let data = b"ID3\x03\0\0\0\0\0\x11TIT2\0\0\0\x07\0\0\x01\xff\xfeH\0i\0";
        assert_eq!(title(data).as_deref(), Some("Hi"));
    }

    #[test]
    fn ignores_tags_without_a_title() {
        for data in [tag(&[("PRIV", "com.apple.streaming")]), tag(&[("TIT2", " ")]), tag(&[]), b"ID3".to_vec(), vec![]]
        {
            assert_eq!(title(&data), None);
        }
        let whole = tag(&[("TPE1", "Artist"), ("TIT2", "Song")]);
        for len in 0..whole.len() {
            assert_eq!(title(&whole[..len]), None);
        }
    }
}
