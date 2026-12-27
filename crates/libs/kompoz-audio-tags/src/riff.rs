//! WAV (RIFF WAVE: its `id3 ` chunk, its `LIST` `INFO` chunk) and AIFF / AIFF-C (IFF: its `ID3 ` chunk, its
//! `NAME`, `AUTH`, `ANNO` and `(c) ` chunks); the length from `fmt ` and `data`, or `COMM` (and `SSND`'s bytes:
//! its bitrate); the rate, channels and sample size from `fmt ` or `COMM`.
//!
//! The ID3v2 tag in its chunk is the file's own (written; made where it has none, appended as a chunk at the end);
//! the `INFO` fields and AIFF's text chunks are updated where the file has them. A chunk that keeps its size is
//! written in place; one after the audio is written where it is, those after it following; one before the audio
//! that changes size takes the padding chunks (`JUNK`, `PAD `, `FLLR`) after it where they make room, else — over
//! an open file — it becomes a padding chunk and its new self is appended at the end, or — over a path — the file
//! is written anew with the audio after it moved.

use crate::error::{Result, TagError};
use crate::io::{Plan, Src};
use crate::model::{AudioFormat, Edits, Fields, RawTag, TagFormat, TagKey, add, join_pair, pair_after, split_pair};
use crate::{Mode, Parsed, id3v2, text};

#[derive(Clone, Copy, Debug)]
struct Chunk {
    id: [u8; 4],
    start: u64,
    size: u64,
    /// Its end, its pad byte included.
    end: u64,
}

impl Chunk {
    fn data_at(&self) -> u64 {
        self.start + 8
    }
}

struct Layout {
    format: AudioFormat,
    big_endian: bool,
    chunks: Vec<Chunk>,
}

/// Whether the file starts as a WAV or an AIFF does.
pub(crate) fn sniff(head: &[u8]) -> Option<AudioFormat> {
    if head.len() < 12 {
        return None;
    }
    match (&head[..4], &head[8..12]) {
        (b"RIFF", b"WAVE") => Some(AudioFormat::Wav),
        (b"FORM", b"AIFF" | b"AIFC") => Some(AudioFormat::Aiff),
        _ => None,
    }
}

fn layout(src: &mut Src<'_>) -> Result<Layout> {
    let head = src.read_up_to(0, 12)?;
    let format = match sniff(&head) {
        Some(f) => f,
        None if head.starts_with(b"RF64") => return Err(TagError::unsupported("RF64 (a WAV over 4 GiB)")),
        None => return Err(TagError::UnknownFormat),
    };
    let big_endian = format == AudioFormat::Aiff;
    let mut chunks = Vec::new();
    let mut at = 12u64;
    while at + 8 <= src.len {
        let h = src.read(at, 8)?;
        let size = u64::from(if big_endian {
            u32::from_be_bytes([h[4], h[5], h[6], h[7]])
        } else {
            u32::from_le_bytes([h[4], h[5], h[6], h[7]])
        });
        let id = [h[0], h[1], h[2], h[3]];
        // (a chunk past the end: the audio's last, cut short — taken to the end)
        let end = (at + 8 + size + (size & 1)).min(src.len);
        let size = size.min(src.len - at - 8);
        chunks.push(Chunk { id, start: at, size, end });
        at = end;
    }
    Ok(Layout { format, big_endian, chunks })
}

fn is_audio(id: &[u8; 4]) -> bool {
    id == b"data" || id == b"SSND"
}

fn is_id3(id: &[u8; 4]) -> bool {
    id.eq_ignore_ascii_case(b"id3 ")
}

fn is_padding(id: &[u8; 4]) -> bool {
    matches!(id, b"JUNK" | b"junk" | b"PAD " | b"FLLR" | b"free")
}

/// The INFO fields of a key.
fn info_id(key: TagKey) -> Option<&'static [u8; 4]> {
    Some(match key {
        TagKey::Title => b"INAM",
        TagKey::Artist => b"IART",
        TagKey::Album => b"IPRD",
        TagKey::Comment => b"ICMT",
        TagKey::Genre => b"IGNR",
        TagKey::Date => b"ICRD",
        TagKey::TrackNumber => b"ITRK",
        _ => return None,
    })
}

/// The track's number and total an INFO list says: its `ITRK`'s (`3`, `3/12`), what it lacks from its `IPRT`'s
/// (ffmpeg writes the track there, `3/12`).
fn info_track(fields: &[([u8; 4], Vec<u8>)]) -> Fields {
    let mut f = Fields::new();
    for name in [b"ITRK", b"IPRT"] {
        if let Some((_, v)) = fields.iter().find(|(id, _)| id == name) {
            let (n, t) = split_pair(&info_text(v));
            for (key, value) in [(TagKey::TrackNumber, n), (TagKey::TrackTotal, t)] {
                if let Some(value) = value
                    && !f.contains_key(&key)
                {
                    add(&mut f, key, value);
                }
            }
        }
    }
    f
}

/// AIFF's text chunk of a key.
fn aiff_id(key: TagKey) -> Option<&'static [u8; 4]> {
    Some(match key {
        TagKey::Title => b"NAME",
        TagKey::Artist => b"AUTH",
        TagKey::Comment => b"ANNO",
        _ => return None,
    })
}

/// A `LIST` `INFO` chunk's fields (after `INFO`): (id, value as stored).
fn info_fields(b: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
    let mut out = Vec::new();
    let mut at = 4usize;
    while at + 8 <= b.len() {
        let id = [b[at], b[at + 1], b[at + 2], b[at + 3]];
        let n = u32::from_le_bytes([b[at + 4], b[at + 5], b[at + 6], b[at + 7]]) as usize;
        let Some(v) = text::span(b, at + 8, n) else { break };
        out.push((id, v.to_vec()));
        at += 8 + n + (n & 1);
    }
    out
}

fn info_bytes(fields: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut out = b"INFO".to_vec();
    for (id, v) in fields {
        out.extend_from_slice(id);
        out.extend_from_slice(&(v.len() as u32).to_le_bytes());
        out.extend_from_slice(v);
        if v.len() & 1 == 1 {
            out.push(0);
        }
    }
    out
}

fn info_text(v: &[u8]) -> String {
    text::utf8_or_latin1(text::trim_nuls(v)).trim().to_string()
}

pub(crate) fn read(src: &mut Src<'_>) -> Result<Parsed> {
    let l = layout(src)?;
    let mut p = Parsed::new(l.format);
    let mut id3_fields = Fields::new();
    let mut legacy = Fields::new();
    let mut byte_rate = None;
    let mut data_len = None;
    // (an AIFF's frames and rate, and its sound data's bytes)
    let mut comm: Option<(u64, f64)> = None;
    let mut ssnd_len = None;
    let aifc = src.read_up_to(8, 4)? == b"AIFC";
    for c in &l.chunks {
        match &c.id {
            id if is_id3(id) && p.pictures.is_empty() && id3_fields.is_empty() => {
                if let Ok(t) = id3v2::Tag::parse(&src.read(c.data_at(), c.size)?) {
                    id3_fields = t.fields();
                    p.pictures = t.pictures();
                    p.raw.extend(t.raw());
                }
            }
            b"LIST" if l.format == AudioFormat::Wav && c.size >= 4 => {
                let b = src.read(c.data_at(), c.size)?;
                if &b[..4] == b"INFO" {
                    let fields = info_fields(&b);
                    for (k, v) in info_track(&fields) {
                        legacy.entry(k).or_insert(v);
                    }
                    for (id, v) in fields {
                        let value = info_text(&v);
                        for key in TagKey::ALL {
                            if key != TagKey::TrackNumber && info_id(key) == Some(&id) {
                                add(&mut legacy, key, value.clone());
                            }
                        }
                        p.raw.push(RawTag {
                            format: TagFormat::RiffInfo,
                            key: text::latin1(&id),
                            values: vec![value],
                            data: v,
                        });
                    }
                }
            }
            b"NAME" | b"AUTH" | b"ANNO" | b"(c) " if l.format == AudioFormat::Aiff => {
                let v = src.read(c.data_at(), c.size)?;
                let value = info_text(&v);
                for key in [TagKey::Title, TagKey::Artist, TagKey::Comment] {
                    if aiff_id(key) == Some(&c.id) && !legacy.contains_key(&key) {
                        add(&mut legacy, key, value.clone());
                    }
                }
                p.raw.push(RawTag {
                    format: TagFormat::AiffText,
                    key: text::latin1(&c.id),
                    values: vec![value],
                    data: v,
                });
            }
            b"fmt " if l.format == AudioFormat::Wav && c.size >= 12 && byte_rate.is_none() => {
                let b = src.read(c.data_at(), c.size.min(40))?;
                let u16le = |at: usize| u32::from(u16::from_le_bytes([b[at], b[at + 1]]));
                let u32le = |at: usize| u64::from(u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]));
                p.channels = crate::positive(u64::from(u16le(2)));
                p.sample_rate = crate::positive(u32le(4));
                byte_rate = Some(u32le(8));
                p.bitrate = crate::positive(u32le(8).saturating_mul(8));
                if b.len() >= 16 {
                    // (PCM and IEEE float, also as WAVE_FORMAT_EXTENSIBLE's subformat: its valid bits)
                    let tag = u16le(0);
                    let (tag, bits) = if tag == 0xFFFE && b.len() >= 26 {
                        let valid = if b.len() >= 20 { u16le(18) } else { 0 };
                        (u16le(24), if valid > 0 { valid } else { u16le(14) })
                    } else {
                        (tag, u16le(14))
                    };
                    if matches!(tag, 1 | 3) && bits > 0 {
                        p.bits_per_sample = Some(bits);
                    }
                }
            }
            b"data" => data_len = Some(c.size),
            b"SSND" if c.size >= 8 => {
                let b = src.read(c.data_at(), 4)?;
                let offset = u64::from(u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
                ssnd_len = Some((c.size - 8).saturating_sub(offset));
            }
            b"COMM" if l.format == AudioFormat::Aiff && c.size >= 18 && comm.is_none() => {
                let b = src.read(c.data_at(), c.size.min(22))?;
                let frames = u64::from(u32::from_be_bytes([b[2], b[3], b[4], b[5]]));
                let rate = extended(&b[8..18]).filter(|r| r.is_finite() && *r > 0.0).unwrap_or(0.0);
                p.channels = crate::positive(u64::from(u16::from_be_bytes([b[0], b[1]])));
                p.sample_rate = crate::positive(rate.round() as u64);
                // (AIFF-C: the sample size of uncompressed audio only, big- or little-endian, integer or float)
                let uncompressed = !aifc
                    || b.get(18..22).is_some_and(|c| {
                        matches!(
                            c,
                            b"NONE"
                                | b"sowt"
                                | b"twos"
                                | b"raw "
                                | b"in24"
                                | b"in32"
                                | b"fl32"
                                | b"FL32"
                                | b"fl64"
                                | b"FL64"
                        )
                    });
                if uncompressed {
                    p.bits_per_sample = crate::positive(u64::from(u16::from_be_bytes([b[6], b[7]])));
                }
                if rate > 0.0 {
                    p.duration_ms = i64::try_from((frames as f64 * 1000.0 / rate) as u64).ok();
                    comm = Some((frames, rate));
                }
            }
            _ => {}
        }
    }
    if let (Some(rate), Some(len)) = (byte_rate, data_len)
        && rate > 0
    {
        p.duration_ms = i64::try_from(len * 1000 / rate).ok();
    }
    if let (Some((frames, rate)), Some(len)) = (comm, ssnd_len)
        && frames > 0
    {
        let bits = (len as f64 * 8.0 * rate / frames as f64).round();
        p.bitrate = if bits >= 1.0 && bits <= f64::from(u32::MAX) { Some(bits as u32) } else { None };
    }
    p.fields = id3_fields;
    for (k, v) in legacy {
        p.fields.entry(k).or_insert(v);
    }
    Ok(p)
}

/// An 80-bit IEEE extended float (AIFF's sample rate).
fn extended(b: &[u8]) -> Option<f64> {
    let exp = i32::from(u16::from_be_bytes([b[0], b[1]]) & 0x7FFF);
    let mant = u64::from_be_bytes(b[2..10].try_into().ok()?);
    if exp == 0 && mant == 0 {
        return Some(0.0);
    }
    let v = mant as f64 * 2f64.powi(exp - 16383 - 63);
    Some(if b[0] & 0x80 != 0 { -v } else { v })
}

fn chunk_bytes(id: &[u8; 4], data: &[u8], big_endian: bool) -> Vec<u8> {
    let mut out = id.to_vec();
    let n = data.len() as u32;
    out.extend_from_slice(&if big_endian { n.to_be_bytes() } else { n.to_le_bytes() });
    out.extend_from_slice(data);
    if data.len() & 1 == 1 {
        out.push(0);
    }
    out
}

/// A chunk's data made `len` bytes long with NULs (`len`: even, at least its length): in an INFO list, the first
/// value that differs from the `old` list's (a NUL-terminated text, more NULs after it; the last where none does);
/// after a text or an ID3v2 tag.
fn padded(id: &[u8; 4], old: &[u8], data: &[u8], len: usize) -> Vec<u8> {
    if id == b"LIST" {
        let mut fields = info_fields(data);
        if !fields.is_empty() {
            let before = info_fields(old);
            let k = fields.iter().position(|f| !before.contains(f)).unwrap_or(fields.len() - 1);
            while info_bytes(&fields).len() < len {
                fields[k].1.push(0);
            }
            return info_bytes(&fields);
        }
    }
    let mut out = data.to_vec();
    out.resize(len.max(data.len()), 0);
    out
}

/// A padding chunk of `len` bytes in all (at least 8).
fn padding_chunk(len: u64, format: AudioFormat) -> Vec<u8> {
    let id = if format == AudioFormat::Aiff { b"FLLR" } else { b"JUNK" };
    let mut out = chunk_bytes(id, &vec![0; (len - 8) as usize], format == AudioFormat::Aiff);
    out.truncate(len as usize);
    out
}

pub(crate) fn plan(src: &mut Src<'_>, edits: &Edits, mode: Mode) -> Result<Plan> {
    let l = layout(src)?;
    if src.len > u64::from(u32::MAX) {
        return Err(TagError::unsupported("a RIFF or IFF file of 4 GiB or more"));
    }
    let be = l.big_endian;
    // (each chunk's new data, where it changes; chunks appended)
    let mut new: Vec<Option<Vec<u8>>> = vec![None; l.chunks.len()];
    let mut appended: Vec<Vec<u8>> = Vec::new();
    match l.chunks.iter().position(|c| is_id3(&c.id)) {
        Some(i) => {
            let c = l.chunks[i];
            let old = id3v2::Tag::parse(&src.read(c.data_at(), c.size)?)?;
            let mut t = old.clone();
            t.apply(edits)?;
            if t != old {
                new[i] = Some(t.to_bytes(Some(c.size))?);
            }
        }
        None => {
            let mut t = id3v2::Tag::new();
            t.apply(edits)?;
            if !t.frames.is_empty() {
                let id: &[u8; 4] = if l.format == AudioFormat::Aiff { b"ID3 " } else { b"id3 " };
                appended.push(chunk_bytes(id, &t.to_bytes(None)?, be));
            }
        }
    }
    for (i, c) in l.chunks.iter().enumerate() {
        if l.format == AudioFormat::Wav && &c.id == b"LIST" && c.size >= 4 {
            let b = src.read(c.data_at(), c.size)?;
            if &b[..4] != b"INFO" {
                continue;
            }
            let old = info_fields(&b);
            let mut fields = old.clone();
            let current = info_track(&old);
            // (the track: `ITRK` its number; `IPRT`, where it has one, `number[/total]` as ffmpeg writes it — a
            // total without a number isn't written to it, the ID3 chunk holds that)
            let track = (edits.field(TagKey::TrackNumber).is_some() || edits.field(TagKey::TrackTotal).is_some())
                .then(|| pair_after(edits, &current, TagKey::TrackNumber, TagKey::TrackTotal));
            let mut changes: Vec<(&[u8; 4], Option<String>)> = Vec::new();
            for key in TagKey::ALL {
                let Some(id) = info_id(key) else { continue };
                if key == TagKey::TrackNumber {
                    if let Some((n, t)) = &track {
                        changes.push((id, n.clone()));
                        if fields.iter().any(|(x, _)| x == b"IPRT") {
                            changes.push((b"IPRT", join_pair(n.as_deref(), t.as_deref())));
                        }
                    }
                } else if let Some(v) = edits.field(key) {
                    changes.push((id, v.first().cloned()));
                }
            }
            for (id, value) in changes {
                let pos = fields.iter().position(|(x, _)| x == id);
                match (pos, value) {
                    (Some(p), Some(v)) => {
                        let mut b = v.into_bytes();
                        b.push(0);
                        fields[p].1 = b;
                    }
                    (Some(p), None) => {
                        fields.remove(p);
                    }
                    (None, Some(v)) => {
                        let mut b = v.into_bytes();
                        b.push(0);
                        fields.push((*id, b));
                    }
                    (None, None) => {}
                }
            }
            if fields != old {
                new[i] = Some(info_bytes(&fields));
            }
        }
        if l.format == AudioFormat::Aiff {
            for key in [TagKey::Title, TagKey::Artist, TagKey::Comment] {
                if aiff_id(key) == Some(&c.id)
                    && l.chunks[..i].iter().all(|o| o.id != c.id)
                    && let Some(v) = edits.field(key)
                {
                    let b = v.first().cloned().unwrap_or_default().into_bytes();
                    if src.read(c.data_at(), c.size)? != b {
                        new[i] = Some(b);
                    }
                }
            }
        }
    }
    let audio = l.chunks.iter().position(|c| is_audio(&c.id)).unwrap_or(l.chunks.len());
    let mut plan = Plan::default();
    plan.data(src.read(0, 8)?);
    plan.copy(8, 4);
    let mut skip_until = 0usize;
    for (i, c) in l.chunks.iter().enumerate() {
        if i < skip_until {
            continue;
        }
        let old_len = c.end - c.start;
        let Some(data) = &new[i] else {
            if is_audio(&c.id) {
                plan.copy(c.start, old_len);
            } else {
                plan.keep(src, c.start, old_len)?;
            }
            continue;
        };
        let mut bytes = chunk_bytes(&c.id, data, be);
        let mut n = bytes.len() as u64;
        // (smaller: the room left a padding chunk, or — less than a chunk's header — NULs after the text)
        if n < old_len {
            if old_len - n >= 8 {
                plan.data(bytes);
                plan.data(padding_chunk(old_len - n, l.format));
                continue;
            }
            let old = src.read(c.data_at(), c.size)?;
            bytes = chunk_bytes(&c.id, &padded(&c.id, &old, data, (old_len - 8) as usize), be);
            n = bytes.len() as u64;
        }
        if n == old_len || i > audio {
            plan.data(bytes);
            continue;
        }
        // (before the audio: the padding chunks after it, where they make room)
        let mut room = old_len;
        let mut j = i + 1;
        while j < l.chunks.len() && is_padding(&l.chunks[j].id) && room < n + 8 && room != n {
            room += l.chunks[j].end - l.chunks[j].start;
            j += 1;
        }
        if n == room || n + 8 <= room {
            plan.data(bytes);
            if room > n {
                plan.data(padding_chunk(room - n, l.format));
            }
            skip_until = j;
            continue;
        }
        match mode {
            Mode::Handle => {
                plan.data(padding_chunk(old_len, l.format));
                appended.push(bytes);
            }
            Mode::Path => plan.data(bytes),
        }
    }
    // (a chunk starts on an even offset: the pad byte a last odd chunk went without)
    if !appended.is_empty() && plan.len() % 2 == 1 {
        plan.data(vec![0]);
    }
    for b in appended {
        plan.data(b);
    }
    // (the RIFF or FORM size)
    let size = (plan.len() - 8) as u32;
    if let Some(crate::io::Seg::Data(d)) = plan.segs.first_mut() {
        d[4..8].copy_from_slice(&if be { size.to_be_bytes() } else { size.to_le_bytes() });
    }
    Ok(plan)
}
