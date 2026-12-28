//! FLAC: its metadata blocks after `fLaC` (an ID3v2 tag before it kept as it is): the VORBIS_COMMENT block, the
//! PICTURE blocks, PADDING; the length, sample rate, channels and bits per sample from STREAMINFO.

use crate::error::{Result, TagError};
use crate::io::{Plan, Src};
use crate::model::{AudioFormat, Edits};
use crate::vorbis::{self, Comments};
use crate::{Mode, Parsed, id3v2};

const STREAMINFO: u8 = 0;
const PADDING: u8 = 1;
const VORBIS_COMMENT: u8 = 4;
const PICTURE: u8 = 6;

/// The padding a FLAC file is given when its metadata must grow (flac's own default): room for later edits.
const NEW_PADDING: u64 = 8192;

/// A metadata block: its type, where its body is and how long.
struct Block {
    kind: u8,
    at: u64,
    len: u64,
}

/// The file's metadata blocks: where `fLaC` is, the blocks, where the audio starts.
struct Layout {
    magic: u64,
    blocks: Vec<Block>,
    audio: u64,
}

fn layout(src: &mut Src<'_>) -> Result<Layout> {
    let magic = id3v2::skip_front(src)?;
    if src.read_up_to(magic, 4)? != b"fLaC" {
        return Err(TagError::UnknownFormat);
    }
    let mut at = magic + 4;
    let mut blocks = Vec::new();
    loop {
        let h = src.read(at, 4)?;
        let len = u64::from(h[1]) << 16 | u64::from(h[2]) << 8 | u64::from(h[3]);
        let kind = h[0] & 0x7F;
        if kind == 127 {
            return Err(TagError::malformed("a FLAC metadata block of the invalid type 127"));
        }
        if at + 4 + len > src.len {
            return Err(TagError::malformed("a FLAC metadata block past the file's end"));
        }
        blocks.push(Block { kind, at: at + 4, len });
        at += 4 + len;
        if h[0] & 0x80 != 0 {
            break;
        }
    }
    if blocks.first().is_none_or(|b| b.kind != STREAMINFO || b.len < 18) {
        return Err(TagError::malformed("a FLAC file without its STREAMINFO block first"));
    }
    Ok(Layout { magic, blocks, audio: at })
}

pub(crate) fn read(src: &mut Src<'_>) -> Result<Parsed> {
    let l = layout(src)?;
    let mut parsed = Parsed::new(AudioFormat::Flac);
    let si = StreamInfo::parse(&src.read(l.blocks[0].at, 18)?);
    if si.rate > 0 {
        parsed.sample_rate = crate::positive(si.rate);
        parsed.channels = Some(si.channels);
        parsed.bits_per_sample = Some(si.bits);
        if si.samples > 0 {
            parsed.duration_ms = i64::try_from(si.samples * 1000 / si.rate).ok();
            // (the frames' bytes: from the metadata's end to the file's, an ID3v1 tag after them left out)
            let mut end = src.len;
            if end >= l.audio + 128 && src.read(end - 128, 3)? == b"TAG" {
                end -= 128;
            }
            parsed.bitrate = crate::average_bitrate(end - l.audio, si.samples, si.rate);
        }
    }
    for b in &l.blocks {
        match b.kind {
            VORBIS_COMMENT if parsed.raw.is_empty() => {
                let (c, _) = Comments::parse(&src.read(b.at, b.len)?)?;
                parsed.fields = c.fields(false);
                parsed.pictures.extend(vorbis::comment_pictures(&c));
                parsed.raw = c.raw();
            }
            PICTURE => {
                if let Ok(p) = vorbis::parse_picture(&src.read(b.at, b.len)?) {
                    parsed.pictures.push(p);
                }
            }
            _ => {}
        }
    }
    Ok(parsed)
}

/// What a STREAMINFO block says of the audio (its first 18 bytes).
pub(crate) struct StreamInfo {
    pub(crate) rate: u64,
    pub(crate) channels: u32,
    pub(crate) bits: u32,
    /// The samples per channel (0: not known).
    pub(crate) samples: u64,
}

impl StreamInfo {
    pub(crate) fn parse(si: &[u8]) -> StreamInfo {
        if si.len() < 18 {
            return StreamInfo { rate: 0, channels: 0, bits: 0, samples: 0 };
        }
        StreamInfo {
            rate: u64::from(si[10]) << 12 | u64::from(si[11]) << 4 | u64::from(si[12]) >> 4,
            channels: u32::from((si[12] >> 1) & 7) + 1,
            bits: (u32::from(si[12] & 1) << 4 | u32::from(si[13]) >> 4) + 1,
            samples: (u64::from(si[13]) & 0x0F) << 32 | u64::from(u32::from_be_bytes([si[14], si[15], si[16], si[17]])),
        }
    }
}

fn header(kind: u8, last: bool, len: usize) -> Result<[u8; 4]> {
    if len >= 1 << 24 {
        return Err(TagError::unsupported("a FLAC metadata block of 16 MiB or more (a picture that large)"));
    }
    Ok([kind | if last { 0x80 } else { 0 }, (len >> 16) as u8, (len >> 8) as u8, len as u8])
}

/// A block of the new metadata: kept from the old file, or new bytes.
enum New {
    Old(usize),
    Bytes(u8, Vec<u8>),
}

pub(crate) fn plan(src: &mut Src<'_>, edits: &Edits, _mode: Mode) -> Result<Plan> {
    let l = layout(src)?;
    let comment_edits = !edits.fields.is_empty() || !edits.raw.is_empty();
    let mut out: Vec<New> = Vec::new();
    let mut comment_done = false;
    let mut pictures_done = false;
    let new_pictures = |src: &mut Src<'_>, out: &mut Vec<New>| -> Result<()> {
        let Some(pictures) = &edits.pictures else { return Ok(()) };
        // (a picture the file has already keeps its block as it is)
        let mut old = Vec::new();
        for (i, b) in l.blocks.iter().enumerate().filter(|(_, b)| b.kind == PICTURE) {
            old.push((i, vorbis::parse_picture(&src.read(b.at, b.len)?).ok()));
        }
        for p in pictures {
            match old.iter().position(|(_, o)| o.as_ref() == Some(p)) {
                Some(k) => out.push(New::Old(old.remove(k).0)),
                None => out.push(New::Bytes(PICTURE, vorbis::picture_bytes(p))),
            }
        }
        Ok(())
    };
    for (i, b) in l.blocks.iter().enumerate() {
        match b.kind {
            PADDING => {}
            VORBIS_COMMENT if !comment_done => {
                comment_done = true;
                let (mut c, _) = Comments::parse(&src.read(b.at, b.len)?)?;
                // (pictures in comments, as Ogg's: the new ones are blocks, these dropped)
                let comment_pictures = edits.pictures.is_some() && !vorbis::comment_pictures(&c).is_empty();
                if comment_edits || comment_pictures {
                    c.apply(edits, false);
                    if comment_pictures {
                        vorbis::set_comment_pictures(&mut c, &[]);
                    }
                    out.push(New::Bytes(VORBIS_COMMENT, c.to_bytes()));
                } else {
                    out.push(New::Old(i));
                }
            }
            PICTURE if edits.pictures.is_some() => {
                if !pictures_done {
                    pictures_done = true;
                    new_pictures(src, &mut out)?;
                }
            }
            _ => out.push(New::Old(i)),
        }
    }
    if !comment_done && comment_edits {
        let mut c = Comments { vendor: b"KompozR".to_vec(), entries: Vec::new() };
        c.apply(edits, false);
        out.insert(1, New::Bytes(VORBIS_COMMENT, c.to_bytes()));
    }
    if !pictures_done {
        new_pictures(src, &mut out)?;
    }
    let size = |n: &New| {
        4 + match n {
            New::Old(i) => l.blocks[*i].len,
            New::Bytes(_, b) => b.len() as u64,
        }
    };
    let used: u64 = out.iter().map(size).sum();
    let room = l.audio - (l.magic + 4);
    // (the padding block: what is left of the old room, else a new one; none where the blocks fill it exactly)
    let padding = if used == room {
        0
    } else if used + 4 <= room {
        room - used
    } else {
        NEW_PADDING + 4
    };
    // (the padding's blocks, each at most 16 MiB: their bodies)
    let mut pads = Vec::new();
    let mut left = padding;
    while left > 0 {
        let mut body = (left - 4).min((1 << 24) - 1);
        if (1..4).contains(&(left - 4 - body)) {
            body -= 4;
        }
        pads.push(body);
        left -= 4 + body;
    }
    let padding = (!pads.is_empty()).then_some(());
    let mut plan = Plan::default();
    plan.copy(0, l.magic + 4);
    let count = out.len();
    for (k, n) in out.into_iter().enumerate() {
        let last = k + 1 == count && padding.is_none();
        match n {
            New::Old(i) => {
                let b = &l.blocks[i];
                let mut h = src.read(b.at - 4, 4)?;
                let flag = if last { 0x80 } else { 0 };
                h[0] = (h[0] & 0x7F) | flag;
                if b.at - 4 == plan.len() && src.read(b.at - 4, 1)?[0] == h[0] {
                    plan.copy(b.at - 4, 4);
                } else {
                    plan.data(h);
                }
                plan.keep(src, b.at, b.len)?;
            }
            New::Bytes(kind, bytes) => {
                plan.data(header(kind, last, bytes.len())?.to_vec());
                plan.data(bytes);
            }
        }
    }
    let n = pads.len();
    for (k, p) in pads.into_iter().enumerate() {
        plan.data(header(PADDING, k + 1 == n, p as usize)?.to_vec());
        plan.data(vec![0; p as usize]);
    }
    plan.copy(l.audio, src.len - l.audio);
    Ok(plan)
}
