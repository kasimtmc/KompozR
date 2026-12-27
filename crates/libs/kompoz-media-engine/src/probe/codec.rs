//! What a codec's own configuration says of a track: the sequence parameter sets of H.264 and HEVC, AV1's sequence
//! header, VP9's record or frame header, AAC's AudioSpecificConfig, (E-)AC-3's, FLAC's and ALAC's records.

use crate::mp4::{AAC_FREQUENCIES, avc_codecs, hevc_codecs};
use kompoz_video::dynamic::{SampleCodec, nal_units, unescape};

/// Bits read from the first on, none past the end.
pub(crate) struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Bits<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Bits<'a> {
        Bits { data, at: 0 }
    }

    /// The next `n` (at most 32) bits.
    pub(crate) fn u(&mut self, n: u32) -> Option<u32> {
        let mut v = 0u32;
        for _ in 0..n {
            let byte = *self.data.get(self.at / 8)?;
            v = (v << 1) | u32::from((byte >> (7 - self.at % 8)) & 1);
            self.at += 1;
        }
        Some(v)
    }

    pub(crate) fn flag(&mut self) -> Option<bool> {
        Some(self.u(1)? == 1)
    }

    pub(crate) fn skip(&mut self, n: usize) -> Option<()> {
        self.at += n;
        (self.at <= self.data.len() * 8).then_some(())
    }

    /// An unsigned Exp-Golomb value.
    pub(crate) fn ue(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while !self.flag()? {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        Some(((1u64 << zeros) - 1 + u64::from(self.u(zeros)?)) as u32)
    }

    /// A signed one.
    fn se(&mut self) -> Option<i64> {
        let v = i64::from(self.ue()?);
        Some(if v % 2 == 1 { (v + 1) / 2 } else { -(v / 2) })
    }

    /// `n` of them (signed or not: as long) passed over.
    fn skip_ue(&mut self, n: usize) -> Option<()> {
        for _ in 0..n {
            self.ue()?;
        }
        Some(())
    }
}

/// H.273's code points as far as they are known.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Codes {
    pub primaries: Option<u8>,
    pub transfer: Option<u8>,
    pub matrix: Option<u8>,
    pub full_range: Option<bool>,
}

impl Codes {
    pub fn new(primaries: u32, transfer: u32, matrix: u32, full_range: Option<bool>) -> Codes {
        // (2: unspecified; 0 and 3 are reserved, but for the matrix's 0: RGB)
        let known = |v: u32| u8::try_from(v).ok().filter(|v| !matches!(v, 0 | 2 | 3));
        let matrix = if matrix == 0 { Some(0) } else { known(matrix) };
        Codes { primaries: known(primaries), transfer: known(transfer), matrix, full_range }
    }

    /// These, what they don't know from `other`.
    pub fn or(self, other: Codes) -> Codes {
        Codes {
            primaries: self.primaries.or(other.primaries),
            transfer: self.transfer.or(other.transfer),
            matrix: self.matrix.or(other.matrix),
            full_range: self.full_range.or(other.full_range),
        }
    }
}

/// What a video codec's configuration says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoConfig {
    /// Its RFC 6381 string.
    pub codecs: Option<String>,
    pub bit_depth: Option<i32>,
    pub codes: Codes,
    /// Its pixels' aspect ratio.
    pub pixel_aspect: Option<(u32, u32)>,
    pub frame_rate: Option<f32>,
    /// Its picture's size (none: its sequence's parameters weren't there).
    pub size: Option<(u32, u32)>,
    /// How many bytes tell the length of its samples' NAL units.
    pub length_size: usize,
}

const ASPECTS: [(u32, u32); 16] = [
    (1, 1),
    (12, 11),
    (10, 11),
    (16, 11),
    (40, 33),
    (24, 11),
    (20, 11),
    (32, 11),
    (80, 33),
    (18, 11),
    (15, 11),
    (64, 33),
    (160, 99),
    (4, 3),
    (3, 2),
    (2, 1),
];

/// The start H.264's and HEVC's video usability information share: the pixels' aspect ratio, the colours, where
/// chroma sits.
fn vui_start(b: &mut Bits, c: &mut VideoConfig) -> Option<()> {
    if b.flag()? {
        let aspect = match b.u(8)? {
            255 => (b.u(16)?, b.u(16)?),
            0 => (0, 0),
            n => ASPECTS.get(n as usize - 1).copied().unwrap_or((0, 0)),
        };
        c.pixel_aspect = Some(aspect).filter(|(w, h)| *w > 0 && *h > 0);
    }
    if b.flag()? {
        b.u(1)?;
    }
    if b.flag()? {
        b.u(3)?;
        let full = b.flag()?;
        c.codes.full_range = Some(full);
        if b.flag()? {
            c.codes = Codes::new(b.u(8)?, b.u(8)?, b.u(8)?, Some(full));
        }
    }
    if b.flag()? {
        b.skip_ue(2)?;
    }
    Some(())
}

/// The frame rate of a clock of `scale` ticks a second, a frame taking `ticks` of them.
pub fn rate(scale: u64, ticks: u64) -> Option<f32> {
    let fps = scale as f64 / ticks as f64;
    (ticks > 0 && (0.01..=1000.0).contains(&fps)).then_some(fps as f32)
}

fn size(w: u64, h: u64) -> Option<(u32, u32)> {
    ((1..=65536).contains(&w) && (1..=65536).contains(&h)).then_some((w as u32, h as u32))
}

/// `(w, h)` without a conformance or cropping window, its offsets in chroma samples (`field`: rows of a field).
fn cropped(b: &mut Bits, (w, h): (u64, u64), chroma: u32, field: u64) -> Option<(u64, u64)> {
    let (l, r, t, bottom) = (b.ue()?, b.ue()?, b.ue()?, b.ue()?);
    let x = if matches!(chroma, 1 | 2) { 2 } else { 1 };
    let y = if chroma == 1 { 2 * field } else { field };
    Some((
        w.saturating_sub(x * (u64::from(l) + u64::from(r))),
        h.saturating_sub(y * (u64::from(t) + u64::from(bottom))),
    ))
}

/// An H.264 sequence parameter set (its NAL unit) into `c` (cut short: what came before).
fn avc_sps(nal: &[u8], c: &mut VideoConfig) -> Option<()> {
    let data = unescape(nal.get(1..)?);
    let mut b = Bits::new(&data);
    let profile = b.u(8)?;
    b.u(16)?;
    b.ue()?;
    let (mut chroma, mut depth) = (1, 8);
    if matches!(profile, 100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135) {
        chroma = b.ue()?;
        if chroma == 3 {
            b.u(1)?;
        }
        depth = b.ue()?.saturating_add(8);
        b.ue()?;
        b.u(1)?;
        if b.flag()? {
            for i in 0..if chroma == 3 { 12 } else { 8 } {
                if b.flag()? {
                    let (mut last, mut next) = (8i64, 8i64);
                    for _ in 0..if i < 6 { 16 } else { 64 } {
                        if next != 0 {
                            next = (last + b.se()?).rem_euclid(256);
                        }
                        last = if next == 0 { last } else { next };
                    }
                }
            }
        }
    }
    c.bit_depth = (8..=14).contains(&depth).then_some(depth as i32);
    b.ue()?;
    match b.ue()? {
        0 => b.skip_ue(1)?,
        1 => {
            b.u(1)?;
            b.skip_ue(2)?;
            let n = b.ue()?.min(255) as usize;
            b.skip_ue(n)?;
        }
        _ => {}
    }
    b.ue()?;
    b.u(1)?;
    let (w, h) = (u64::from(b.ue()?) + 1, u64::from(b.ue()?) + 1);
    let frames_only = b.flag()?;
    if !frames_only {
        b.u(1)?;
    }
    b.u(1)?;
    let field = if frames_only { 1 } else { 2 };
    let mut shown = (w * 16, h * 16 * field);
    if b.flag()? {
        shown = cropped(&mut b, shown, chroma, field)?;
    }
    c.size = size(shown.0, shown.1);
    if b.flag()? {
        vui_start(&mut b, c)?;
        if b.flag()? {
            let (ticks, scale) = (b.u(32)?, b.u(32)?);
            // (a tick is a field's)
            c.frame_rate = rate(scale.into(), u64::from(ticks) * 2);
        }
    }
    Some(())
}

/// An HEVC sequence parameter set (its NAL unit) into `c` (cut short: what came before).
fn hevc_sps(nal: &[u8], c: &mut VideoConfig) -> Option<()> {
    let data = unescape(nal.get(2..)?);
    let mut b = Bits::new(&data);
    b.u(4)?;
    let sub_layers = b.u(3)? as usize;
    b.u(1)?;
    // (the general profile, tier and level, then the sub-layers')
    b.skip(96)?;
    let mut present = Vec::new();
    for _ in 0..sub_layers {
        present.push((b.flag()?, b.flag()?));
    }
    if sub_layers > 0 {
        b.skip(2 * (8 - sub_layers))?;
    }
    for (profile, level) in present {
        b.skip(if profile { 88 } else { 0 } + if level { 8 } else { 0 })?;
    }
    b.ue()?;
    let chroma = b.ue()?;
    if chroma == 3 {
        b.u(1)?;
    }
    let mut shown = (u64::from(b.ue()?), u64::from(b.ue()?));
    if b.flag()? {
        shown = cropped(&mut b, shown, chroma, 1)?;
    }
    c.size = size(shown.0, shown.1);
    let depth = b.ue()?.saturating_add(8);
    c.bit_depth = (8..=16).contains(&depth).then_some(depth as i32);
    b.ue()?;
    let poc_bits = b.ue()?.checked_add(4).filter(|n| *n <= 16)?;
    let first = if b.flag()? { 0 } else { sub_layers };
    b.skip_ue(3 * (sub_layers + 1 - first))?;
    b.skip_ue(6)?;
    // (scaling lists, when they are enabled and said here)
    if b.flag()? && b.flag()? {
        for size_id in 0..4 {
            for _ in (0..6).step_by(if size_id == 3 { 3 } else { 1 }) {
                if b.flag()? {
                    let coefficients = 64.min(1 << (4 + (size_id << 1)));
                    b.skip_ue(coefficients + usize::from(size_id > 1))?;
                } else {
                    b.ue()?;
                }
            }
        }
    }
    b.u(2)?;
    if b.flag()? {
        b.u(8)?;
        b.skip_ue(2)?;
        b.u(1)?;
    }
    let sets = b.ue()?;
    if sets > 64 {
        return None;
    }
    let (mut before, mut after) = (Vec::new(), Vec::new());
    for i in 0..sets {
        (before, after) = reference_set(&mut b, i > 0, &before, &after)?;
    }
    if b.flag()? {
        for _ in 0..b.ue()?.min(32) {
            b.u(poc_bits + 1)?;
        }
    }
    b.u(2)?;
    if b.flag()? {
        vui_start(&mut b, c)?;
        b.u(3)?;
        if b.flag()? {
            b.skip_ue(4)?;
        }
        if b.flag()? {
            let (ticks, scale) = (b.u(32)?, b.u(32)?);
            c.frame_rate = rate(scale.into(), ticks.into());
        }
    }
    Some(())
}

/// HEVC's st_ref_pic_set (7.3.7, 7.4.8): the pictures it refers to before and after its own, by their distances. A
/// set may be told by its differences from the one read before it (`before`, `after`), so each is worked out.
fn reference_set(b: &mut Bits, may_predict: bool, before: &[i64], after: &[i64]) -> Option<(Vec<i64>, Vec<i64>)> {
    if may_predict && b.flag()? {
        let negative = b.flag()?;
        let distance = i64::from(b.ue()?) + 1;
        let delta = if negative { -distance } else { distance };
        let mut kept = Vec::new();
        for _ in 0..=before.len() + after.len() {
            kept.push(b.flag()? || b.flag()?);
        }
        let moved = |pictures: &[i64], first: usize| -> Vec<Option<i64>> {
            pictures.iter().enumerate().map(|(i, d)| kept[first + i].then_some(d + delta)).collect()
        };
        let (from_before, from_after) = (moved(before, 0), moved(after, before.len()));
        let itself = kept[kept.len() - 1].then_some(delta);
        let new_before = from_after.iter().rev().chain([&itself]).chain(&from_before);
        let new_after = from_before.iter().rev().chain([&itself]).chain(&from_after);
        return Some((
            new_before.flatten().copied().filter(|d| *d < 0).collect(),
            new_after.flatten().copied().filter(|d| *d > 0).collect(),
        ));
    }
    let (n, m) = (b.ue()?, b.ue()?);
    if n > 16 || m > 16 {
        return None;
    }
    let mut list = |count: u32, sign: i64| {
        let mut at = 0;
        let mut out = Vec::new();
        for _ in 0..count {
            at += sign * (i64::from(b.ue()?) + 1);
            b.u(1)?;
            out.push(at);
        }
        Some(out)
    };
    Some((list(n, -1)?, list(m, 1)?))
}

/// `nal` read into `c` if it is a sequence parameter set; whether it was.
fn sps(nal: &[u8], codec: SampleCodec, c: &mut VideoConfig) -> bool {
    let Some(&first) = nal.first() else { return false };
    match codec {
        SampleCodec::H264 if first & 0x1f == 7 => avc_sps(nal, c),
        SampleCodec::Hevc if (first >> 1) & 0x3f == 33 => hevc_sps(nal, c),
        _ => return false,
    };
    true
}

/// What the parameters inside a coded sample say, for streams whose configuration has none (`avc3`, `hev1`).
pub fn read_sample_parameters(sample: &[u8], codec: SampleCodec, c: &mut VideoConfig) {
    if codec == SampleCodec::Av1 {
        av1_obus(sample, c);
    } else {
        nal_units(sample, c.length_size.clamp(1, 4)).into_iter().any(|nal| sps(nal, codec, c));
    }
}

/// The configuration a decoder is given as its codec's own units (Android's `csd-0`): H.264's and HEVC's parameter sets
/// with start codes, AV1's `av1C`.
pub fn decoder_config(mime: &str, config: &[u8]) -> VideoConfig {
    let (codec, kind) = match mime {
        "video/avc" if config.first() == Some(&1) => return avc("avc1", config),
        "video/hevc" if config.first() == Some(&1) => return hevc("hvc1", config),
        "video/av01" => return av1(config),
        "video/avc" => (SampleCodec::H264, 7),
        "video/hevc" => (SampleCodec::Hevc, 33),
        _ => return VideoConfig::default(),
    };
    let mut c = VideoConfig { length_size: 4, ..VideoConfig::default() };
    read_sample_parameters(config, codec, &mut c);
    let is_sps = |nal: &&[u8]| {
        nal.first().is_some_and(|b| if codec == SampleCodec::H264 { b & 0x1f == kind } else { b >> 1 & 0x3f == kind })
    };
    // (a set's profile and level are laid out as the records' are, an entry that keeps them in its samples)
    c.codecs = nal_units(config, 4).into_iter().find(is_sps).and_then(|nal| {
        let set = unescape(&nal[..nal.len().min(64)]);
        if codec == SampleCodec::H264 { avc_codecs("avc3", &set) } else { hevc_codecs("hev1", set.get(2..)?) }
    });
    c
}

/// MPEG-1's or MPEG-2's sequence header in a picture's data (ISO 13818-2), with what MPEG-2 adds after it.
pub fn mpeg_video(data: &[u8]) -> VideoConfig {
    let mut c = VideoConfig::default();
    let start = |at: usize, code: u8| {
        let rest = data.get(at..)?;
        Some(at + rest.windows(4).position(|w| w == [0, 0, 1, code])? + 4)
    };
    let mut read = || {
        let sequence = start(0, 0xB3)?;
        let mut b = Bits::new(&data[sequence..]);
        let (w, h, aspect) = (b.u(12)?, b.u(12)?, b.u(4)?);
        let (n, d) = [(24_000, 1001), (24, 1), (25, 1), (30_000, 1001), (30, 1), (50, 1), (60_000, 1001), (60, 1)]
            .get((b.u(4)? as usize).checked_sub(1)?)
            .copied()?;
        (c.size, c.bit_depth, c.frame_rate) = (size(w.into(), h.into()), Some(8), rate(n, d));
        // (MPEG-2's extension; MPEG-1 has none, its pixels taken as square)
        let mut b = Bits::new(&data[start(sequence, 0xB5)?..]);
        if b.u(4)? != 1 {
            return None;
        }
        b.u(8 + 1 + 2)?;
        let (w, h) = (b.u(2)? << 12 | w, b.u(2)? << 12 | h);
        b.u(12 + 1 + 8 + 1)?;
        let (more_n, more_d) = (u64::from(b.u(2)?) + 1, u64::from(b.u(5)?) + 1);
        (c.size, c.frame_rate) = (size(w.into(), h.into()), rate(n * more_n, d * more_d));
        // (the shape of the whole picture)
        let shape = [(4, 3), (16, 9), (221, 100)].get((aspect as usize).wrapping_sub(2));
        c.pixel_aspect = shape.filter(|_| w > 0 && h > 0).map(|(x, y)| (x * h, y * w));
        let mut b = Bits::new(&data[start(start(sequence, 0xB5)?, 0xB5)?..]);
        if b.u(4)? == 2 {
            b.u(3)?;
            if b.flag()? {
                c.codes = Codes::new(b.u(8)?, b.u(8)?, b.u(8)?, None);
            }
        }
        Some(())
    };
    read();
    c
}

/// What the 16-bit length at `at` counts.
fn prefixed<'a>(b: &'a [u8], at: &mut usize) -> Option<&'a [u8]> {
    let n = usize::from(u16::from_be_bytes([*b.get(*at)?, *b.get(*at + 1)?]));
    let data = b.get(*at + 2..*at + 2 + n)?;
    *at += 2 + n;
    Some(data)
}

/// An `avcC` record.
pub fn avc(entry: &str, record: &[u8]) -> VideoConfig {
    let mut c = VideoConfig {
        codecs: avc_codecs(entry, record),
        length_size: usize::from(record.get(4).map_or(3, |b| b & 3)) + 1,
        ..VideoConfig::default()
    };
    let mut at = 6;
    for _ in 0..record.get(5).map_or(0, |n| n & 0x1f) {
        let Some(nal) = prefixed(record, &mut at) else { break };
        if sps(nal, SampleCodec::H264, &mut c) {
            break;
        }
    }
    // (the profiles below High have 8 bits)
    if c.bit_depth.is_none() && record.get(1).is_some_and(|p| matches!(p, 66 | 77 | 88)) {
        c.bit_depth = Some(8);
    }
    c
}

/// An `hvcC` record.
pub fn hevc(entry: &str, record: &[u8]) -> VideoConfig {
    let mut c = VideoConfig {
        codecs: hevc_codecs(entry, record),
        length_size: usize::from(record.get(21).map_or(3, |b| b & 3)) + 1,
        ..VideoConfig::default()
    };
    let mut at = 23;
    'arrays: for _ in 0..record.get(22).copied().unwrap_or(0) {
        let Some(count) = record.get(at + 1..at + 3) else { break };
        let count = u16::from_be_bytes([count[0], count[1]]);
        at += 3;
        for _ in 0..count {
            let Some(nal) = prefixed(record, &mut at) else { break 'arrays };
            if sps(nal, SampleCodec::Hevc, &mut c) {
                break 'arrays;
            }
        }
    }
    c.bit_depth = c.bit_depth.or(record.get(17).map(|b| i32::from(b & 7) + 8));
    c
}

/// An `av1C` record.
pub fn av1(record: &[u8]) -> VideoConfig {
    let mut c = VideoConfig { length_size: 4, ..VideoConfig::default() };
    if let &[_, a, b, _, ..] = record {
        let depth = match (b & 0x40 != 0, b & 0x20 != 0) {
            (true, true) => 12,
            (true, false) => 10,
            _ => 8,
        };
        let tier = if b & 0x80 != 0 { 'H' } else { 'M' };
        c.codecs = Some(format!("av01.{}.{:02}{tier}.{depth:02}", a >> 5, a & 0x1f));
        c.bit_depth = Some(depth);
        av1_obus(&record[4..], &mut c);
    }
    c
}

/// The sequence header among OBUs, into `c`.
fn av1_obus(data: &[u8], c: &mut VideoConfig) {
    let mut at = 0;
    while let Some(&header) = data.get(at) {
        at += 1 + usize::from(header & 4 != 0);
        let mut size = data.len();
        if header & 2 != 0 {
            let mut v = 0u64;
            for i in 0..8 {
                let Some(&b) = data.get(at) else { return };
                at += 1;
                v |= u64::from(b & 0x7f) << (7 * i);
                if b & 0x80 == 0 {
                    break;
                }
            }
            size = v.min(data.len() as u64) as usize;
        }
        let end = (at + size).min(data.len());
        if (header >> 3) & 0xf == 1 {
            av1_sequence(data.get(at..end).unwrap_or(&[]), c);
            return;
        }
        at = end.max(at);
    }
}

/// AV1's sequence_header_obu (5.5.1).
fn av1_sequence(data: &[u8], c: &mut VideoConfig) -> Option<()> {
    let mut b = Bits::new(data);
    let profile = b.u(3)?;
    b.u(1)?;
    let reduced = b.flag()?;
    if reduced {
        b.u(5)?;
    } else {
        let mut delay_bits = None;
        if b.flag()? {
            let (ticks, scale) = (b.u(32)?, b.u(32)?);
            if b.flag()? {
                let per_picture = u64::from(b.ue()?) + 1;
                c.frame_rate = rate(scale.into(), u64::from(ticks).saturating_mul(per_picture));
            }
            if b.flag()? {
                delay_bits = Some(b.u(5)? as usize + 1);
                b.u(32)?;
                b.u(10)?;
            }
        }
        let display_delay = b.flag()?;
        for _ in 0..=b.u(5)? {
            b.u(12)?;
            if b.u(5)? > 7 {
                b.u(1)?;
            }
            if let Some(n) = delay_bits
                && b.flag()?
            {
                b.skip(2 * n + 1)?;
            }
            if display_delay && b.flag()? {
                b.u(4)?;
            }
        }
    }
    let (w, h) = (b.u(4)? + 1, b.u(4)? + 1);
    c.size = size(u64::from(b.u(w)?) + 1, u64::from(b.u(h)?) + 1);
    if !reduced && b.flag()? {
        b.u(7)?;
    }
    b.u(3)?;
    if !reduced {
        b.u(4)?;
        let order_hint = b.flag()?;
        if order_hint {
            b.u(2)?;
        }
        // (screen content tools chosen per frame or forced on: integer motion vectors chosen, or forced on or off)
        if (b.flag()? || b.flag()?) && !b.flag()? {
            b.u(1)?;
        }
        if order_hint {
            b.u(3)?;
        }
    }
    b.u(3)?;
    let high = b.flag()?;
    let twelve = profile == 2 && high && b.flag()?;
    c.bit_depth = Some(if twelve { 12 } else { 8 + 2 * i32::from(high) });
    let mono = profile != 1 && b.flag()?;
    let (p, t, m) = if b.flag()? { (b.u(8)?, b.u(8)?, b.u(8)?) } else { (2, 2, 2) };
    // (sRGB is full range, unsaid)
    let full = (!mono && (p, t, m) == (1, 13, 0)) || b.flag()?;
    c.codes = Codes::new(p, t, m, Some(full));
    Some(())
}

/// A `vpcC` record (after its version and flags).
pub fn vpc(entry: &str, record: &[u8]) -> VideoConfig {
    let mut c = VideoConfig::default();
    if let &[profile, level, bits, p, t, m, ..] = record {
        let depth = i32::from(bits >> 4);
        c.codecs = Some(format!("{entry}.{profile:02}.{level:02}.{depth:02}"));
        c.bit_depth = Some(depth).filter(|d| (8..=12).contains(d));
        c.codes = Codes::new(p.into(), t.into(), m.into(), Some(bits & 1 == 1));
    }
    c
}

/// Matroska's VP9 CodecPrivate: features, each an id (1 profile, 2 level, 3 bit depth), a length and its value.
pub fn vp9_features(private: &[u8]) -> VideoConfig {
    let mut found = [None; 4];
    let mut rest = private;
    while let &[id, 1, value, ..] = rest {
        if let Some(f) = found.get_mut(usize::from(id)) {
            *f = Some(value);
        }
        rest = &rest[3..];
    }
    let depth = found[3].filter(|d| (8..=12).contains(d));
    VideoConfig {
        codecs: match (found[1], found[2]) {
            (Some(profile), Some(level)) => Some(format!("vp09.{profile:02}.{level:02}.{:02}", depth.unwrap_or(8))),
            _ => None,
        },
        bit_depth: depth.map(i32::from),
        ..VideoConfig::default()
    }
}

/// The RFC 6381 string of a VP9 stream that doesn't say its level: the lowest whose picture size and luma rate hold it
/// (Annex A).
pub fn vp9_codecs(profile: u32, depth: i32, width: i32, height: i32, frame_rate: f32) -> Option<String> {
    const LEVELS: [(u32, u64, u64); 14] = [
        (10, 829_440, 36_864),
        (11, 2_764_800, 73_728),
        (20, 4_608_000, 122_880),
        (21, 9_216_000, 245_760),
        (30, 20_736_000, 552_960),
        (31, 36_864_000, 983_040),
        (40, 83_558_400, 2_228_224),
        (41, 160_432_128, 2_228_224),
        (50, 311_951_360, 8_912_896),
        (51, 588_251_136, 8_912_896),
        (52, 1_176_502_272, 8_912_896),
        (60, 1_176_502_272, 35_651_584),
        (61, 2_353_004_544, 35_651_584),
        (62, 4_706_009_088, 35_651_584),
    ];
    let size = u64::try_from(width).ok()? * u64::try_from(height).ok()?;
    let rate = (size as f64 * f64::from(frame_rate)) as u64;
    let level = LEVELS.iter().find(|l| size > 0 && rate <= l.1 && size <= l.2)?.0;
    Some(format!("vp09.{profile:02}.{level}.{depth:02}"))
}

/// A VP9 key frame's uncompressed header (6.2): its profile; its depth and colours into `c`, where that doesn't know
/// them.
pub fn vp9_frame(sample: &[u8], c: &mut VideoConfig) -> Option<u32> {
    let mut b = Bits::new(sample);
    if b.u(2)? != 2 {
        return None;
    }
    let profile = b.u(1)? + 2 * b.u(1)?;
    if profile == 3 {
        b.u(1)?;
    }
    // (neither a frame shown again nor an inter frame)
    if b.u(2)? != 0 {
        return None;
    }
    b.u(2)?;
    if b.u(24)? != 0x49_83_42 {
        return None;
    }
    let depth = match profile {
        0 | 1 => 8,
        _ if b.flag()? => 12,
        _ => 10,
    };
    c.bit_depth = c.bit_depth.or(Some(depth));
    let space = b.u(3)?;
    let full = space == 7 || b.flag()?;
    let (primaries, matrix) = match space {
        1 => (5, 6),
        2 => (1, 1),
        3 => (6, 6),
        4 => (7, 7),
        5 => (9, 9),
        7 => (1, 0),
        _ => (2, 2),
    };
    c.codes = c.codes.or(Codes::new(primaries, 2, matrix, Some(full)));
    Some(profile)
}

/// An audio track's channels and sample rate as its codec's configuration says them.
pub type AudioShape = (Option<i32>, Option<i32>);

/// AAC's AudioSpecificConfig (ISO 14496-3): what it is decoded to, spectral band replication and parametric stereo
/// counted where they are signalled.
pub fn aac(config: &[u8]) -> AudioShape {
    let mut out = (None, None);
    aac_config(config, &mut out);
    out
}

fn aac_config(config: &[u8], out: &mut AudioShape) -> Option<()> {
    fn object(b: &mut Bits) -> Option<u32> {
        match b.u(5)? {
            31 => Some(32 + b.u(6)?),
            n => Some(n),
        }
    }
    fn frequency(b: &mut Bits) -> Option<i32> {
        match b.u(4)? {
            15 => Some(b.u(24)? as i32),
            n => AAC_FREQUENCIES.get(n as usize).map(|f| *f as i32),
        }
    }
    let mut b = Bits::new(config);
    let kind = object(&mut b)?;
    out.1 = Some(frequency(&mut b)?);
    let layout = b.u(4)?;
    out.0 = match layout {
        n @ 1..=6 => Some(n as i32),
        7 | 12 | 14 => Some(8),
        11 => Some(7),
        _ => None,
    };
    if matches!(kind, 5 | 29) {
        out.1 = Some(frequency(&mut b)?);
        if kind == 29 && layout == 1 {
            out.0 = Some(2);
        }
        return Some(());
    }
    // (signalled after the configuration, where old decoders don't look)
    if !matches!(kind, 1..=4) || layout == 0 {
        return Some(());
    }
    b.u(1)?;
    if b.flag()? {
        b.u(14)?;
    }
    b.u(1)?;
    if b.u(11)? == 0x2b7 && object(&mut b)? == 5 && b.flag()? {
        out.1 = Some(frequency(&mut b)?);
        if b.u(11)? == 0x548 && b.flag()? && layout == 1 {
            out.0 = Some(2);
        }
    }
    Some(())
}

const AC3_CHANNELS: [i32; 8] = [2, 1, 2, 3, 3, 4, 4, 5];
const AC3_RATES: [i32; 3] = [48_000, 44_100, 32_000];

/// A `dac3` record.
pub fn ac3(record: &[u8]) -> AudioShape {
    fn read(mut b: Bits) -> Option<AudioShape> {
        let rate = AC3_RATES.get(b.u(2)? as usize).copied();
        b.u(8)?;
        let channels = AC3_CHANNELS[b.u(3)? as usize] + b.u(1)? as i32;
        Some((Some(channels), rate))
    }
    read(Bits::new(record)).unwrap_or_default()
}

/// A `dec3` record: its first independent substream, and the channels its dependent ones add.
pub fn eac3(record: &[u8]) -> AudioShape {
    fn read(mut b: Bits) -> Option<AudioShape> {
        b.u(16)?;
        let rate = AC3_RATES.get(b.u(2)? as usize).copied();
        b.u(10)?;
        let mut channels = AC3_CHANNELS[b.u(3)? as usize] + b.u(1)? as i32;
        b.u(3)?;
        if b.u(4)? > 0 {
            // (chan_loc from its bit 8 down: a second low-frequency one, a centre high; pairs high, wide and at the
            // sides; one above, one behind; pairs behind and left and right of the centre)
            for n in [1, 1, 2, 2, 2, 1, 1, 2, 2] {
                channels += n * b.u(1)? as i32;
            }
        }
        Some((Some(channels), rate))
    }
    read(Bits::new(record)).unwrap_or_default()
}

/// FLAC's STREAMINFO, from its metadata block's header on.
pub fn flac(block: &[u8]) -> AudioShape {
    fn read(mut b: Bits) -> Option<AudioShape> {
        b.skip(32 + 80)?;
        let rate = b.u(20)? as i32;
        Some((Some(b.u(3)? as i32 + 1), Some(rate).filter(|r| *r > 0)))
    }
    read(Bits::new(block)).unwrap_or_default()
}

/// ALAC's magic cookie (its 24 bytes).
pub fn alac(cookie: &[u8]) -> AudioShape {
    let rate = cookie.get(20..24).map(|r| u32::from_be_bytes([r[0], r[1], r[2], r[3]]));
    (
        cookie.get(9).map(|n| i32::from(*n)).filter(|n| *n > 0),
        rate.and_then(|r| i32::try_from(r).ok()).filter(|r| *r > 0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_configurations_say_what_is_decoded() {
        // LC 48 kHz stereo; HE-AAC (24 kHz core) signalled first, HE-AAC v2 mono core; LC with it signalled after.
        assert_eq!(aac(&[0x11, 0x90]), (Some(2), Some(48_000)));
        assert_eq!(aac(&[0x2b, 0x11, 0x88, 0x00]), (Some(2), Some(48_000)));
        assert_eq!(aac(&[0xeb, 0x09, 0x88, 0x00]), (Some(2), Some(48_000)));
        assert_eq!(aac(&[0x13, 0x10, 0x56, 0xe5, 0x98]), (Some(2), Some(48_000)));
        assert_eq!(aac(&[0x11]), (None, None));
        // AC-3 3/2 with a low-frequency channel; E-AC-3 the same, then a pair behind.
        assert_eq!(ac3(&[0x10, 0x3d, 0xe0]), (Some(6), Some(48_000)));
        assert_eq!(eac3(&[0x06, 0x00, 0x20, 0x0f, 0x00]), (Some(6), Some(48_000)));
        assert_eq!(eac3(&[0x06, 0x00, 0x20, 0x0f, 0x02, 0x02]), (Some(8), Some(48_000)));
    }

    #[test]
    fn reference_sets_told_by_their_differences_are_worked_out() {
        // (inter: 1, sign: 1 (negative), abs_delta_minus1 ue 0: "1"; three kept)
        let bits = [0b1111_1100];
        let got = reference_set(&mut Bits::new(&bits), true, &[-1], &[1]);
        // From -1 and 1, a step of -1: -2, 0 (left out: the picture itself) and -1.
        assert_eq!(got, Some((vec![-1, -2], vec![])));
    }
}
