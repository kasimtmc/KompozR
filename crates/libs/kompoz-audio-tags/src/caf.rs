//! (stage 21) Apple's Core Audio Format (`.caf`): its `info` chunk's strings (title, artist, album, track number,
//! year, genre, comments, composer, lyricist, copyright… as Apple names them) read; the length, rate, bits,
//! channels and bitrate from its `desc`, `pakt` and `data` chunks. Not written: a save says it isn't supported.

use crate::error::{Result, TagError};
use crate::io::Src;
use crate::model::{AudioFormat, RawTag, TagFormat, TagKey, add, add_pair};
use crate::text;
use crate::{Parsed, average_bitrate};

/// Whether the file's first bytes are a CAF file's.
pub(crate) fn sniff(head: &[u8]) -> bool {
    head.starts_with(b"caff") && head.get(4..6) == Some(&[0, 1])
}

/// The field an `info` key is (Apple's names, and those FFmpeg writes).
fn key_of(name: &str) -> Option<TagKey> {
    Some(match name.to_ascii_lowercase().as_str() {
        "title" => TagKey::Title,
        "artist" => TagKey::Artist,
        "album" => TagKey::Album,
        "album artist" | "album_artist" => TagKey::AlbumArtist,
        "year" | "recorded date" | "date" => TagKey::Date,
        "genre" => TagKey::Genre,
        "comments" | "comment" => TagKey::Comment,
        "composer" => TagKey::Composer,
        _ => return None,
    })
}

pub(crate) fn read(src: &mut Src<'_>) -> Result<Parsed> {
    if !sniff(&src.read_up_to(0, 8)?) {
        return Err(TagError::UnknownFormat);
    }
    let mut p = Parsed::new(AudioFormat::Caf);
    let (mut desc, mut valid_frames, mut data_bytes) = (None, None, None);
    let mut at = 8u64;
    while at + 12 <= src.len {
        let h = src.read(at, 12)?;
        let size = i64::from_be_bytes(h[4..12].try_into().unwrap_or_default());
        let body = at + 12;
        // (-1: the data chunk, to the file's end)
        let size =
            if size == -1 && &h[..4] == b"data" { src.len - body } else { u64::try_from(size).unwrap_or(u64::MAX) };
        if body.checked_add(size).is_none_or(|e| e > src.len) {
            break;
        }
        match &h[..4] {
            b"desc" if size >= 32 => desc = Some(src.read(body, 32)?),
            b"pakt" if size >= 24 => {
                let b = src.read(body, 24)?;
                valid_frames = u64::try_from(i64::from_be_bytes(b[8..16].try_into().unwrap_or_default())).ok();
            }
            b"data" => data_bytes = Some(size.saturating_sub(4)),
            b"info" if size >= 4 => {
                let b = src.read(body, size.min(1 << 20))?;
                let mut strings = b[4..].split(|&c| c == 0).map(text::utf8_or_latin1);
                let count = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
                for _ in 0..count {
                    let (Some(k), Some(v)) = (strings.next(), strings.next()) else { break };
                    match k.to_ascii_lowercase().as_str() {
                        "track number" | "track" => {
                            add_pair(&mut p.fields, TagKey::TrackNumber, TagKey::TrackTotal, &v)
                        }
                        "disc" | "disc number" => add_pair(&mut p.fields, TagKey::DiscNumber, TagKey::DiscTotal, &v),
                        name => {
                            if let Some(key) = key_of(name) {
                                add(&mut p.fields, key, v.clone());
                            }
                        }
                    }
                    p.raw.push(RawTag {
                        format: TagFormat::CafInfo,
                        key: k,
                        data: v.clone().into_bytes(),
                        values: vec![v],
                    });
                }
            }
            _ => {}
        }
        at = body + size;
    }
    let Some(d) = desc else { return Ok(p) };
    let rate = f64::from_be_bytes(d[..8].try_into().unwrap_or_default());
    let u32at = |at: usize| u32::from_be_bytes(d[at..at + 4].try_into().unwrap_or_default());
    let (format, bytes_per_packet, frames_per_packet, channels, bits) =
        (&d[8..12], u32at(16), u32at(20), u32at(24), u32at(28));
    if !(1.0..1e7).contains(&rate) {
        return Ok(p);
    }
    let rate = rate.round() as u32;
    p.sample_rate = Some(rate);
    p.channels = Some(channels).filter(|c| *c > 0);
    p.bits_per_sample = Some(bits).filter(|b| *b > 0 && format != b"aac ");
    let frames = valid_frames.or_else(|| {
        (bytes_per_packet > 0 && frames_per_packet > 0)
            .then(|| data_bytes.map(|b| b / u64::from(bytes_per_packet) * u64::from(frames_per_packet)))
            .flatten()
    });
    if let Some(frames) = frames {
        p.duration_ms = frames.checked_mul(1000).and_then(|ms| i64::try_from(ms / u64::from(rate)).ok());
        if let Some(bytes) = data_bytes {
            p.bitrate = average_bitrate(bytes, frames, u64::from(rate));
        }
    }
    Ok(p)
}
