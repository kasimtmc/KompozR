//! MPEG audio (MP3; AAC in ADTS): ID3v2 at the start (its own tag, written), APEv2 and ID3v1 at the end (updated
//! where the file has them); the length and the bitrate from a Xing/Info or VBRI header, else from the first
//! frame's bitrate; the sample rate and channels from its header.

use crate::error::{Result, TagError};
use crate::io::{Plan, Src};
use crate::model::{AudioFormat, Edits, Fields};
use crate::{Mode, Parsed, ape, id3v1, id3v2};

/// Where the file's tags are.
struct Layout {
    /// The first ID3v2 tag's length (0: none); the audio starts after it (other ID3v2 tags after it are kept as
    /// they are, in the audio's part).
    front: u64,
    /// Where the audio starts after every ID3v2 tag.
    audio: u64,
    /// The APE tag: its start and end, its items' bytes' place and count.
    ape: Option<(u64, u64, u64, u64, u32)>,
    /// The ID3v1 tag's start.
    v1: Option<u64>,
    /// Where the audio ends.
    end: u64,
}

/// Whether `h` starts an MPEG audio frame (or an ADTS frame): its sync, a version, layer, bitrate and rate that
/// exist.
pub(crate) fn frame_header(h: &[u8]) -> Option<(u32, u32, u32, u32)> {
    if h.len() < 4 || h[0] != 0xFF || h[1] & 0xE0 != 0xE0 {
        return None;
    }
    let version = (h[1] >> 3) & 3; // 0: 2.5, 2: 2, 3: 1
    let layer = (h[1] >> 1) & 3; // 1: III, 2: II, 3: I
    if version == 1 {
        return None;
    }
    if layer == 0 {
        // (ADTS: AAC)
        return (h[1] & 0xF6 == 0xF0).then_some((0, 0, 0, 0));
    }
    let bitrate_index = usize::from(h[2] >> 4);
    let rate_index = usize::from((h[2] >> 2) & 3);
    if bitrate_index == 0 || bitrate_index == 15 || rate_index == 3 {
        return None;
    }
    const V1: [[u32; 15]; 3] = [
        [0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448],
        [0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384],
        [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320],
    ];
    const V2: [[u32; 15]; 2] = [
        [0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256],
        [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
    ];
    let l = usize::from(3 - layer); // 0: I, 1: II, 2: III
    let bitrate = if version == 3 { V1[l][bitrate_index] } else { V2[l.min(1)][bitrate_index] };
    let rate = [44100, 48000, 32000][rate_index]
        / match version {
            3 => 1,
            2 => 2,
            _ => 4,
        };
    let samples = match (l, version) {
        (0, _) => 384,
        (1, _) => 1152,
        (_, 3) => 1152,
        _ => 576,
    };
    Some((bitrate * 1000, rate, samples, u32::from(version)))
}

fn layout(src: &mut Src<'_>) -> Result<Layout> {
    let first = id3v2::tag_len(&src.read_up_to(0, 10)?).unwrap_or(0);
    let audio = id3v2::skip_front(src)?;
    let mut end = src.len;
    let mut v1 = None;
    if end >= audio + 128 && src.read(end - 128, 3)? == b"TAG" {
        v1 = Some(end - 128);
        end -= 128;
    }
    let mut ape = None;
    if end >= audio + 32
        && let Some((start, _, size, count)) = ape::locate(&src.read(end - 32, 32)?, end)
        && start >= audio
    {
        let items_at = end - u64::from(size);
        ape = Some((start, end, items_at, u64::from(size) - 32, count));
        end = start;
    }
    if first == 0 && !(frame_header(&src.read_up_to(audio, 4)?).is_some()) {
        return Err(TagError::UnknownFormat);
    }
    Ok(Layout { front: first, audio, ape, v1, end })
}

/// Whether the file starts as an MP3 does (an ID3v2 tag, or an MPEG audio frame).
pub(crate) fn sniff(head: &[u8]) -> bool {
    id3v2::tag_len(head).is_some() || frame_header(head).is_some()
}

pub(crate) fn read(src: &mut Src<'_>) -> Result<Parsed> {
    let l = layout(src)?;
    let mut p = Parsed::new(AudioFormat::Mp3);
    let mut v2_fields = Fields::new();
    if l.front > 0
        && let Ok(t) = id3v2::Tag::parse(&src.read(0, l.front)?)
    {
        v2_fields = t.fields();
        p.pictures = t.pictures();
        p.raw = t.raw();
    }
    let mut ape_fields = Fields::new();
    if let Some((_, _, items_at, items_len, count)) = l.ape {
        let t = ape::Tag::parse(&src.read(items_at, items_len)?, count);
        ape_fields = t.fields();
        if p.pictures.is_empty() {
            p.pictures = t.pictures();
        }
        p.raw.extend(t.raw());
    }
    let mut v1_fields = Fields::new();
    if let Some(at) = l.v1
        && let Some(t) = id3v1::Tag::parse(&src.read(at, 128)?)
    {
        v1_fields = t.fields();
        p.raw.extend(t.raw());
    }
    // (each key from the first tag that has it: ID3v2, APEv2, ID3v1)
    p.fields = v2_fields;
    for other in [ape_fields, v1_fields] {
        for (k, v) in other {
            p.fields.entry(k).or_insert(v);
        }
    }
    stream(src, l.audio, l.end, &mut p)?;
    Ok(p)
}

/// AAC's sample rates by their index (ADTS' header, an `AudioSpecificConfig`).
pub(crate) const AAC_RATES: [u32; 13] =
    [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];

/// AAC's channels by their channel configuration (ADTS' header, an `AudioSpecificConfig`; 0: said elsewhere).
pub(crate) fn aac_channels(config: u8) -> Option<u32> {
    match config {
        1..=6 => Some(u32::from(config)),
        7 | 12 | 14 => Some(8),
        11 => Some(7),
        13 => Some(24),
        _ => None,
    }
}

/// The audio's properties from its first frame: its sample rate and channels from its header; its length and
/// average bitrate from its Xing or VBRI header (its frame and byte counts; a LAME `Info` header's constant
/// bitrate from the first audio frame after it), else — a constant bitrate — from its header's bitrate.
fn stream(src: &mut Src<'_>, audio: u64, end: u64, p: &mut Parsed) -> Result<()> {
    let h = src.read_up_to(audio, 200)?;
    let Some((bitrate, rate, samples, version)) = frame_header(&h) else { return Ok(()) };
    if rate == 0 {
        // (ADTS: AAC's rate and channels from its header; no length without counting its frames)
        p.sample_rate = AAC_RATES.get(usize::from((h[2] >> 2) & 0x0F)).copied();
        p.channels = aac_channels(((h[2] & 1) << 2) | (h[3] >> 6));
        return Ok(());
    }
    let mono = h[3] >> 6 == 3;
    p.sample_rate = Some(rate);
    p.channels = Some(if mono { 1 } else { 2 });
    let side = match (version == 3, mono) {
        (true, false) => 32,
        (true, true) => 17,
        (false, false) => 17,
        (false, true) => 9,
    };
    // (the frame count and the audio's bytes; and LAME's encoder delay and padding after a Xing/Info header, the
    // samples it added)
    let mut gap = 0u64;
    let mut constant = true;
    let mut bytes = end - audio;
    let frames = {
        let x = 4 + side;
        if h.len() >= x + 12 && (&h[x..x + 4] == b"Xing" || &h[x..x + 4] == b"Info") && h[x + 7] & 1 != 0 {
            let flags = h[x + 7];
            constant = &h[x..x + 4] == b"Info";
            if flags & 2 != 0 && h.len() >= x + 16 {
                let n = u64::from(u32::from_be_bytes([h[x + 12], h[x + 13], h[x + 14], h[x + 15]]));
                if n > 0 {
                    bytes = n;
                }
            }
            let lame = x
                + 12
                + if flags & 2 != 0 { 4 } else { 0 }
                + if flags & 4 != 0 { 100 } else { 0 }
                + if flags & 8 != 0 { 4 } else { 0 };
            if h.len() >= lame + 24
                && (&h[lame..lame + 4] == b"LAME" || &h[lame..lame + 4] == b"Lavc" || &h[lame..lame + 4] == b"Lavf")
            {
                let d = &h[lame + 21..lame + 24];
                let delay = (u64::from(d[0]) << 4) | (u64::from(d[1]) >> 4);
                let padding = ((u64::from(d[1]) & 0x0F) << 8) | u64::from(d[2]);
                gap = delay + padding;
            }
            Some(u32::from_be_bytes([h[x + 8], h[x + 9], h[x + 10], h[x + 11]]))
        } else if h.len() >= 36 + 18 && &h[36..40] == b"VBRI" {
            constant = false;
            let n = u64::from(u32::from_be_bytes([h[46], h[47], h[48], h[49]]));
            if n > 0 {
                bytes = n;
            }
            Some(u32::from_be_bytes([h[50], h[51], h[52], h[53]]))
        } else {
            None
        }
    };
    let ms = match frames {
        Some(n) => {
            let total = u64::from(n) * u64::from(samples);
            // (an Info header's file is of a constant bitrate: its first audio frame's, the frame after the
            // header's — which an encoder may have given a higher bitrate, to hold the header)
            let next = if constant {
                let slot = if (h[1] >> 1) & 3 == 3 { 4 } else { 1 };
                let len = u64::from(samples / 8 / slot * bitrate / rate + slot * u32::from((h[2] >> 1) & 1));
                frame_header(&src.read_up_to(audio + len, 4)?).filter(|f| f.1 == rate && f.0 > 0).map(|f| f.0)
            } else {
                None
            };
            p.bitrate = next.or_else(|| crate::average_bitrate(bytes, total, u64::from(rate)));
            total.saturating_sub(gap) * 1000 / u64::from(rate)
        }
        None if bitrate > 0 => {
            p.bitrate = Some(bitrate);
            (end - audio) * 8000 / u64::from(bitrate)
        }
        None => return Ok(()),
    };
    p.duration_ms = i64::try_from(ms).ok();
    Ok(())
}

pub(crate) fn plan(src: &mut Src<'_>, edits: &Edits, _mode: Mode) -> Result<Plan> {
    let l = layout(src)?;
    let mut plan = Plan::default();
    // (the ID3v2 tag: changed where its frames change; a new one where the file has none)
    let old = if l.front > 0 { Some(id3v2::Tag::parse(&src.read(0, l.front)?)?) } else { None };
    let mut tag = old.clone().unwrap_or_else(id3v2::Tag::new);
    tag.apply(edits)?;
    if old.as_ref() == Some(&tag) || (old.is_none() && tag.frames.is_empty()) {
        plan.copy(0, l.front);
    } else {
        plan.data(tag.to_bytes((l.front > 0).then_some(l.front))?);
    }
    plan.copy(l.front, l.end - l.front);
    if let Some((start, end, items_at, items_len, count)) = l.ape {
        let old = ape::Tag::parse(&src.read(items_at, items_len)?, count);
        let mut t = old.clone();
        t.apply(edits);
        t.apply_raw(edits);
        if t == old {
            plan.keep(src, start, end - start)?;
        } else {
            plan.data(t.to_bytes());
        }
    }
    if let Some(at) = l.v1 {
        let bytes = src.read(at, 128)?;
        match id3v1::Tag::parse(&bytes) {
            Some(mut t) => {
                t.apply(edits);
                if t.bytes[..] == bytes[..] {
                    plan.keep(src, at, 128)?;
                } else {
                    plan.data(t.bytes.to_vec());
                }
            }
            None => plan.keep(src, at, 128)?,
        }
    }
    Ok(plan)
}
