//! (stage 21) DSD's files: DSF (an ID3v2 tag at its end, where its header's metadata pointer says; written there,
//! the header's file size and pointer set) and DSDIFF (`.dff`: an `ID3 ` chunk, as its taggers write it — written
//! where it is, the FRM8's size set, or a new one at the file's end; its `DIIN` chunk's title and artist read). The
//! length, rate (the 1-bit stream's), channels and bitrate from DSF's `fmt ` chunk, DSDIFF's `PROP` chunk and its
//! sound data's length (a DST-compressed one's frame count).

use crate::error::{Result, TagError};
use crate::io::{Plan, Src};
use crate::model::{AudioFormat, Edits, Fields, TagKey, add};
use crate::{Mode, Parsed, id3v2};

/// The format a file's first bytes say.
pub(crate) fn sniff(head: &[u8]) -> Option<AudioFormat> {
    if head.starts_with(b"DSD ") && head.get(4..12) == Some(&28u64.to_le_bytes()[..]) {
        Some(AudioFormat::Dsf)
    } else if head.starts_with(b"FRM8") && head.get(12..16) == Some(b"DSD ") {
        Some(AudioFormat::Dff)
    } else {
        None
    }
}

fn u64le(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap_or_default())
}

fn u64be(b: &[u8], at: usize) -> u64 {
    u64::from_be_bytes(b[at..at + 8].try_into().unwrap_or_default())
}

/// The tag's fields, pictures and raw tags into `p`.
fn take_id3(bytes: &[u8], p: &mut Parsed) {
    if let Ok(t) = id3v2::Tag::parse(bytes) {
        p.fields = t.fields();
        p.pictures = t.pictures();
        p.raw = t.raw();
    }
}

/// A DSF file's layout: its `fmt ` chunk's bytes, where its audio ends and its tag (its place and length).
struct Dsf {
    fmt: Vec<u8>,
    end: u64,
    tag: Option<(u64, u64)>,
}

fn dsf(src: &mut Src<'_>) -> Result<Dsf> {
    let head = src.read(0, 28)?;
    let pointer = u64le(&head, 20);
    let fmt_head = src.read(28, 12)?;
    if &fmt_head[..4] != b"fmt " {
        return Err(TagError::malformed("a DSF file without its fmt chunk after its header"));
    }
    let fmt_size = u64le(&fmt_head, 4);
    if !(52..=4096).contains(&fmt_size) {
        return Err(TagError::malformed("a DSF fmt chunk of a size not its"));
    }
    let fmt = src.read(28, fmt_size)?;
    let data_at = 28 + fmt_size;
    let data = src.read(data_at, 12)?;
    if &data[..4] != b"data" {
        return Err(TagError::malformed("a DSF file without its data chunk after its fmt chunk"));
    }
    let data_end = data_at.checked_add(u64le(&data, 4)).filter(|e| *e <= src.len);
    let Some(data_end) = data_end else { return Err(TagError::malformed("a DSF data chunk past the file's end")) };
    // (the tag: where the pointer says, at the audio's end or after it; none past the file's end)
    let tag = (pointer != 0 && pointer >= data_end && pointer < src.len)
        .then(|| (pointer, id3v2::tag_len(&src.read_up_to(pointer, 10).unwrap_or_default())))
        .and_then(|(at, len)| Some((at, len.filter(|l| at + l <= src.len)?)));
    Ok(Dsf { fmt, end: data_end, tag })
}

/// A DSDIFF chunk: its id, its data's place and size.
struct Chunk {
    id: [u8; 4],
    at: u64,
    size: u64,
}

impl Chunk {
    fn data_at(&self) -> u64 {
        self.at + 12
    }

    /// Where the next chunk starts (its data padded to an even length).
    fn end(&self) -> u64 {
        self.data_at() + self.size + (self.size & 1)
    }
}

/// A DSDIFF file's chunks (its FRM8's, in order); where they end.
fn dff(src: &mut Src<'_>) -> Result<(Vec<Chunk>, u64)> {
    let head = src.read(0, 16)?;
    let end = 12u64.checked_add(u64be(&head, 4)).filter(|e| *e <= src.len).unwrap_or(src.len);
    let mut chunks = Vec::new();
    let mut at = 16;
    while at + 12 <= end {
        let h = src.read(at, 12)?;
        let size = u64be(&h, 4);
        let c = Chunk { id: h[..4].try_into().unwrap_or_default(), at, size };
        if c.data_at().checked_add(size).is_none_or(|e| e > end) {
            return Err(TagError::malformed(format!("a DSDIFF chunk at {at} past its FRM8's end")));
        }
        at = c.end();
        chunks.push(c);
    }
    Ok((chunks, end))
}

pub(crate) fn read(src: &mut Src<'_>) -> Result<Parsed> {
    let head = src.read_up_to(0, 16)?;
    let format = sniff(&head).ok_or(TagError::UnknownFormat)?;
    let mut p = Parsed::new(format);
    if format == AudioFormat::Dsf {
        let d = dsf(src)?;
        if let Some((at, len)) = d.tag {
            take_id3(&src.read(at, len)?, &mut p);
        }
        let u32at = |at: usize| u32::from_le_bytes(d.fmt[at..at + 4].try_into().unwrap_or_default());
        let (channels, rate, samples) = (u32at(24), u32at(28), u64le(&d.fmt, 36));
        p.channels = Some(channels).filter(|c| *c > 0);
        p.sample_rate = Some(rate).filter(|r| *r > 0);
        p.bits_per_sample = Some(1);
        p.bitrate = rate.checked_mul(channels).filter(|b| *b > 0);
        if rate > 0 {
            p.duration_ms = samples.checked_mul(1000).and_then(|ms| i64::try_from(ms / u64::from(rate)).ok());
        }
        return Ok(p);
    }
    let (chunks, _) = dff(src)?;
    let (mut rate, mut channels, mut sound_bytes, mut frames) = (0u32, 0u32, None, None);
    let mut diin = Fields::new();
    for c in &chunks {
        match &c.id {
            b"ID3 " if p.raw.is_empty() => take_id3(&src.read(c.data_at(), c.size)?, &mut p),
            b"PROP" => {
                let prop = src.read(c.data_at(), c.size.min(1 << 16))?;
                let mut at = 4;
                while at + 12 <= prop.len() {
                    let size = u64be(&prop, at + 4) as usize;
                    let Some(data) = prop.get(at + 12..(at + 12).saturating_add(size)) else { break };
                    match &prop[at..at + 4] {
                        b"FS  " if data.len() >= 4 => rate = u32::from_be_bytes([data[0], data[1], data[2], data[3]]),
                        b"CHNL" if data.len() >= 2 => channels = u32::from(u16::from_be_bytes([data[0], data[1]])),
                        _ => {}
                    }
                    at += 12 + size + (size & 1);
                }
            }
            b"DSD " => sound_bytes = Some(c.size),
            b"DST " => {
                // (its FRTE: its frame count and frame rate)
                let frte = src.read_up_to(c.data_at(), 18)?;
                if frte.len() == 18 && &frte[..4] == b"FRTE" {
                    let n = u32::from_be_bytes([frte[12], frte[13], frte[14], frte[15]]);
                    frames = Some((u64::from(n), u64::from(u16::from_be_bytes([frte[16], frte[17]]))));
                }
            }
            b"DIIN" => {
                let diin_bytes = src.read(c.data_at(), c.size.min(1 << 16))?;
                let mut at = 0;
                while at + 12 <= diin_bytes.len() {
                    let size = u64be(&diin_bytes, at + 4) as usize;
                    let Some(data) = diin_bytes.get(at + 12..(at + 12).saturating_add(size)) else { break };
                    let key = match &diin_bytes[at..at + 4] {
                        b"DITI" => Some(TagKey::Title),
                        b"DIAR" => Some(TagKey::Artist),
                        _ => None,
                    };
                    if let Some(key) = key
                        && data.len() >= 4
                    {
                        let n = (u32::from_be_bytes([data[0], data[1], data[2], data[3]]) as usize).min(data.len() - 4);
                        add(&mut diin, key, crate::text::utf8_or_latin1(&data[4..4 + n]).trim().to_string());
                    }
                    at += 12 + size + (size & 1);
                }
            }
            _ => {}
        }
    }
    for (k, v) in diin {
        p.fields.entry(k).or_insert(v);
    }
    p.sample_rate = Some(rate).filter(|r| *r > 0);
    p.channels = Some(channels).filter(|c| *c > 0);
    p.bits_per_sample = Some(1);
    p.bitrate = rate.checked_mul(channels).filter(|b| *b > 0);
    let ms = match (sound_bytes, frames) {
        (Some(bytes), _) if rate > 0 && channels > 0 => {
            bytes.checked_mul(8000).map(|b| b / (u64::from(rate) * u64::from(channels)))
        }
        (_, Some((n, per_second))) if per_second > 0 => Some(n * 1000 / per_second),
        _ => None,
    };
    p.duration_ms = ms.and_then(|ms| i64::try_from(ms).ok());
    Ok(p)
}

/// The tag after `edits`, from the old one's bytes (none: a new one); none where it would hold nothing, or nothing
/// changed (`Ok(None)` with `same`).
fn edited(old: Option<&[u8]>, edits: &Edits) -> Result<(Option<Vec<u8>>, bool)> {
    let before = old.map(id3v2::Tag::parse).transpose()?;
    let mut tag = before.clone().unwrap_or_else(id3v2::Tag::new);
    tag.apply(edits)?;
    if before.as_ref() == Some(&tag) || (before.is_none() && tag.frames.is_empty()) {
        return Ok((None, true));
    }
    Ok(((!tag.frames.is_empty()).then(|| tag.to_bytes(None)).transpose()?, false))
}

pub(crate) fn plan(src: &mut Src<'_>, edits: &Edits, _mode: Mode) -> Result<Plan> {
    let head = src.read_up_to(0, 16)?;
    let format = sniff(&head).ok_or(TagError::UnknownFormat)?;
    let mut plan = Plan::default();
    if format == AudioFormat::Dsf {
        let d = dsf(src)?;
        let old = match d.tag {
            Some((at, len)) => Some(src.read(at, len)?),
            None => None,
        };
        let (tag, same) = edited(old.as_deref(), edits)?;
        if same {
            plan.copy(0, src.len);
            return Ok(plan);
        }
        // (the header: the file's new size, the tag's place — none: 0 —, then the audio as it is, then the tag)
        let tag = tag.unwrap_or_default();
        let mut header = src.read(0, 28)?;
        header[12..20].copy_from_slice(&(d.end + tag.len() as u64).to_le_bytes());
        header[20..28].copy_from_slice(&(if tag.is_empty() { 0 } else { d.end }).to_le_bytes());
        plan.data(header);
        plan.copy(28, d.end - 28);
        plan.data(tag);
        return Ok(plan);
    }
    let (chunks, end) = dff(src)?;
    let found = chunks.iter().position(|c| &c.id == b"ID3 ");
    let old = match found {
        Some(i) => Some(src.read(chunks[i].data_at(), chunks[i].size)?),
        None => None,
    };
    let (tag, same) = edited(old.as_deref(), edits)?;
    if same {
        plan.copy(0, src.len);
        return Ok(plan);
    }
    // (a DST file's index says its frames' places: nothing after them moves)
    let (from, to) = match found {
        Some(i) => (chunks[i].at, chunks[i].end()),
        None => (end, end),
    };
    if chunks.iter().any(|c| &c.id == b"DSTI" && c.at >= to) && to < end {
        return Err(TagError::unsupported("a DSDIFF file's ID3 chunk before its DST index (its places would move)"));
    }
    let mut chunk = Vec::new();
    if let Some(tag) = tag {
        chunk.extend(b"ID3 ");
        chunk.extend((tag.len() as u64).to_be_bytes());
        let odd = tag.len() & 1 == 1;
        chunk.extend(tag);
        if odd {
            chunk.push(0);
        }
    }
    let size = (end - 12) - (to - from) + chunk.len() as u64;
    let mut header = src.read(0, 16)?;
    header[4..12].copy_from_slice(&size.to_be_bytes());
    plan.data(header);
    plan.copy(16, from - 16);
    plan.data(chunk);
    plan.copy(to, src.len - to);
    Ok(plan)
}
