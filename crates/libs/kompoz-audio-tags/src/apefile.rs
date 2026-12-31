//! (stage 21) WavPack's (`.wv`) and Monkey's Audio's (`.ape`) files: APEv2 at their end, their encoders' own tag (an
//! ID3v1 after it read and updated where the file has one; an ID3v2 before a Monkey's Audio file read, kept as it
//! is), a new APEv2 tag written where the file has none; the length, sample rate, bits, channels and bitrate from
//! the first block's header (WavPack) or the file's header (Monkey's Audio).

use crate::error::{Result, TagError};
use crate::io::{Plan, Src};
use crate::model::{AudioFormat, Edits, Fields};
use crate::{Mode, Parsed, ape, id3v1, id3v2};

/// Where the file's tags are.
struct Layout {
    format: AudioFormat,
    /// Where the audio starts (after a Monkey's Audio file's ID3v2 tags; 0 for WavPack).
    audio: u64,
    /// The APE tag: its start and end, its items' bytes' place and length, their count.
    ape: Option<(u64, u64, u64, u64, u32)>,
    /// The ID3v1 tag's start.
    v1: Option<u64>,
    /// Where the audio ends.
    end: u64,
}

/// The format a file's first bytes say (`head`: after any ID3v2 tag for Monkey's Audio).
pub(crate) fn sniff(head: &[u8]) -> Option<AudioFormat> {
    if head.starts_with(b"wvpk") {
        Some(AudioFormat::WavPack)
    } else if head.starts_with(b"MAC ") {
        Some(AudioFormat::MonkeysAudio)
    } else {
        None
    }
}

fn layout(src: &mut Src<'_>) -> Result<Layout> {
    let audio = id3v2::skip_front(src)?;
    let format = sniff(&src.read_up_to(audio, 4)?).ok_or(TagError::UnknownFormat)?;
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
        ape = Some((start, end, end - u64::from(size), u64::from(size) - 32, count));
        end = start;
    }
    Ok(Layout { format, audio, ape, v1, end })
}

pub(crate) fn read(src: &mut Src<'_>) -> Result<Parsed> {
    let l = layout(src)?;
    let mut p = Parsed::new(l.format);
    let mut fields = Fields::new();
    if let Some((_, _, items_at, items_len, count)) = l.ape {
        let t = ape::Tag::parse(&src.read(items_at, items_len)?, count);
        fields = t.fields();
        p.pictures = t.pictures();
        p.raw.extend(t.raw());
    }
    let mut others = Vec::new();
    if let Some(at) = l.v1
        && let Some(t) = id3v1::Tag::parse(&src.read(at, 128)?)
    {
        others.push(t.fields());
        p.raw.extend(t.raw());
    }
    let front = id3v2::tag_len(&src.read_up_to(0, 10)?).unwrap_or(0);
    if front > 0
        && let Ok(t) = id3v2::Tag::parse(&src.read(0, front)?)
    {
        others.push(t.fields());
        if p.pictures.is_empty() {
            p.pictures = t.pictures();
        }
        p.raw.extend(t.raw());
    }
    // (each key from the first tag that has it: APEv2, ID3v1, an ID3v2 before)
    for other in others {
        for (k, v) in other {
            fields.entry(k).or_insert(v);
        }
    }
    p.fields = fields;
    let head = src.read_up_to(l.audio, 4096)?;
    let samples = match l.format {
        AudioFormat::WavPack => wavpack(&head, &mut p),
        _ => monkeys_audio(&head, &mut p),
    };
    if let (Some(samples), Some(rate)) = (samples, p.sample_rate) {
        p.duration_ms = samples.checked_mul(1000).and_then(|ms| i64::try_from(ms / u64::from(rate)).ok());
        p.bitrate = crate::average_bitrate(l.end - l.audio, samples, u64::from(rate));
    }
    Ok(p)
}

/// WavPack's sample rates by their index in a block's flags.
const WAVPACK_RATES: [u32; 15] =
    [6000, 8000, 9600, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000, 64000, 88200, 96000, 192000];

/// A WavPack file's properties from its first block (`h`): its rate, bits and channels (its sub-blocks' where
/// they say them); its samples.
fn wavpack(h: &[u8], p: &mut Parsed) -> Option<u64> {
    if h.len() < 32 {
        return None;
    }
    let u32le = |at: usize| u32::from_le_bytes([h[at], h[at + 1], h[at + 2], h[at + 3]]);
    let flags = u32le(24);
    let dsd = flags & 0x8000_0000 != 0;
    let mut rate = WAVPACK_RATES.get(((flags >> 23) & 0xF) as usize).copied();
    let mut channels = if flags & 4 != 0 { 1 } else { 2 };
    // (its bytes per sample, less the bits shifted out)
    let bits = ((flags & 3) + 1) * 8;
    p.bits_per_sample = Some(bits - ((flags >> 13) & 0x1F).min(bits - 1));
    // (the sub-blocks: a channel count, a rate of no index)
    let block_end = (u32le(4) as usize + 8).min(h.len());
    let mut at = 32;
    while at + 2 <= block_end {
        let id = h[at];
        let (words, start) = if id & 0x80 != 0 {
            let Some(b) = h.get(at + 1..at + 4) else { break };
            (u32::from_le_bytes([b[0], b[1], b[2], 0]) as usize, at + 4)
        } else {
            (usize::from(h[at + 1]), at + 2)
        };
        let len = words * 2 - usize::from(id & 0x40 != 0 && words > 0);
        let Some(data) = h.get(start..start + len) else { break };
        match id & 0x3F {
            0x0D if !data.is_empty() => {
                channels = if data.len() == 6 {
                    u32::from(data[0]) + 1 + (u32::from(data[2] & 0xF) << 8)
                } else {
                    u32::from(data[0])
                };
            }
            0x27 if data.len() >= 3 => rate = Some(u32::from_le_bytes([data[0], data[1], data[2], 0])),
            _ => {}
        }
        at = start + words * 2;
    }
    // (a DSD stream's rate: its bytes' — 8 bits each — times 8)
    p.sample_rate = rate.filter(|r| *r > 0).map(|r| if dsd { r * 8 } else { r });
    p.channels = Some(channels).filter(|c| *c > 0);
    if dsd {
        p.bits_per_sample = Some(1);
    }
    let total = u32le(12);
    let version = u16::from_le_bytes([h[8], h[9]]);
    // (all ones: unknown; its high byte from version 0x407 on)
    (total != u32::MAX).then(|| {
        let high = if version >= 0x407 { u64::from(h[11]) } else { 0 };
        let samples = (high << 32) | u64::from(total);
        if dsd { samples * 8 } else { samples }
    })
}

/// A Monkey's Audio file's properties from its header (`h`, from its `MAC `): its rate, bits and channels; its
/// samples.
fn monkeys_audio(h: &[u8], p: &mut Parsed) -> Option<u64> {
    let u16le = |at: usize| h.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32le = |at: usize| h.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let version = u16le(4)?;
    let (blocks_per_frame, final_blocks, frames, bits, channels, rate) = if version >= 3980 {
        let at = u32le(8)? as usize;
        (u32le(at + 4)?, u32le(at + 8)?, u32le(at + 12)?, u16le(at + 16)?, u16le(at + 18)?, u32le(at + 20)?)
    } else {
        let (compression, flags) = (u16le(6)?, u16le(8)?);
        let bits = if flags & 1 != 0 {
            8
        } else if flags & 8 != 0 {
            24
        } else {
            16
        };
        let blocks_per_frame = if version >= 3950 {
            73728 * 4
        } else if version >= 3900 || (version >= 3800 && compression == 4000) {
            73728
        } else {
            9216
        };
        (blocks_per_frame, u32le(28)?, u32le(24)?, bits, u16le(10)?, u32le(12)?)
    };
    p.sample_rate = Some(rate).filter(|r| *r > 0);
    p.bits_per_sample = Some(u32::from(bits)).filter(|b| *b > 0);
    p.channels = Some(u32::from(channels)).filter(|c| *c > 0);
    (frames > 0).then(|| u64::from(frames - 1) * u64::from(blocks_per_frame) + u64::from(final_blocks))
}

pub(crate) fn plan(src: &mut Src<'_>, edits: &Edits, _mode: Mode) -> Result<Plan> {
    let l = layout(src)?;
    let mut plan = Plan::default();
    plan.copy(0, l.end);
    match l.ape {
        Some((start, end, items_at, items_len, count)) => {
            let old = ape::Tag::parse(&src.read(items_at, items_len)?, count);
            let mut t = old.clone();
            t.apply(edits);
            t.apply_raw_own(edits);
            if t == old {
                plan.keep(src, start, end - start)?;
            } else if !t.items.is_empty() {
                plan.data(t.to_bytes());
            }
        }
        // (none: a new one, the encoders' own tag)
        None => {
            let mut t = ape::Tag::default();
            t.apply(edits);
            t.apply_raw_own(edits);
            if !t.items.is_empty() {
                plan.data(t.to_bytes());
            }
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
