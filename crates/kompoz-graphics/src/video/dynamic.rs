//! Dynamic HDR metadata and Dolby Vision's configuration (stage 17 V8), read the same on every platform.
//!
//! - HDR10+ (SMPTE ST 2094-40, "application 4"): per-scene metadata in an ITU-T T.35 message — in HEVC and H.264
//!   SEI (user_data_registered_itu_t_t35), AV1 metadata OBUs, Matroska's BlockAdditional, or MediaCodec's
//!   `hdr10-plus-info`. [`Hdr10Plus::parse_t35`] reads it; [`DynamicHdr`] is what the tone mapper uses of it per
//!   frame (the scene's brightest light instead of the whole content's MaxCLL: dark scenes aren't dimmed for a
//!   bright one elsewhere in the film).
//! - Dolby Vision: [`DolbyVisionConfig`] (the `dvcC`/`dvvC`/`dvwC` box: profile, level, which layers, the base
//!   layer's compatibility) and [`DolbyVisionConfig::playback`]: how a device plays it — its Dolby Vision decoder,
//!   or the base layer as HDR10, HLG or SDR where that base is compatible, or not at all (profile 5's IPT base shown
//!   by anything but a Dolby Vision decoder is wrong colours: refused).

use super::{ColorPrimaries, ColorTransfer, YCbCrMatrix};

/// What a frame's dynamic HDR metadata says, for tone mapping it.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct DynamicHdr {
    /// The scene's brightest light (the largest of maxscl R, G, B), cd/m².
    pub scene_peak_nits: f32,
    /// The scene's average of max(R, G, B), cd/m².
    pub scene_average_nits: f32,
    /// The display the metadata was made for (targeted_system_display_maximum_luminance), cd/m².
    pub target_display_nits: f32,
}

/// HDR10+'s metadata of a scene (the first processing window's; KompozR uses its luminances).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Hdr10Plus {
    pub targeted_system_display_maximum_luminance: u32,
    /// maxscl R, G, B in cd/m².
    pub maxscl: [f32; 3],
    pub average_maxrgb: f32,
    /// (percentage, percentile in cd/m²)
    pub percentiles: Vec<(u8, f32)>,
    /// The knee point (0..1) and Bézier anchors (0..1) of the tone mapping curve, if the scene has one.
    pub knee: Option<(f32, f32)>,
    pub bezier_anchors: Vec<f32>,
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn read(&mut self, n: u32) -> Option<u32> {
        let mut v = 0u32;
        for _ in 0..n {
            let byte = *self.data.get(self.at / 8)?;
            v = (v << 1) | u32::from((byte >> (7 - self.at % 8)) & 1);
            self.at += 1;
        }
        Some(v)
    }
}

impl Hdr10Plus {
    /// An ITU-T T.35 message (from its country code on: 0xB5, provider 0x003C, provider-oriented 0x0001,
    /// application 4) read; none if it isn't HDR10+'s or is cut short.
    pub fn parse_t35(payload: &[u8]) -> Option<Hdr10Plus> {
        if payload.len() < 7 || payload[0] != 0xB5 || payload[1..3] != [0x00, 0x3C] || payload[3..5] != [0x00, 0x01] {
            return None;
        }
        let mut b = Bits { data: &payload[5..], at: 0 };
        if b.read(8)? != 4 {
            return None;
        }
        let _version = b.read(8)?;
        let windows = b.read(2)?.max(1);
        for _ in 1..windows {
            // (window geometry: upper-left/lower-right corners 16 bits each, centre 16+16, angle 8, semi-axes 16×3,
            // overlap process 1)
            b.read(16 * 4)?;
            b.read(16 * 2)?;
            b.read(8)?;
            b.read(16 * 3)?;
            b.read(1)?;
        }
        let target = b.read(27)?;
        if b.read(1)? == 1 {
            let (rows, cols) = (b.read(5)?, b.read(5)?);
            for _ in 0..rows * cols {
                b.read(4)?;
            }
        }
        let mut out = Hdr10Plus { targeted_system_display_maximum_luminance: target, ..Hdr10Plus::default() };
        for w in 0..windows {
            let mut maxscl = [0.0; 3];
            for m in &mut maxscl {
                // (units of 0.00001 of 10000 cd/m²: a tenth of a cd/m²)
                *m = b.read(17)? as f32 / 10.0;
            }
            let average = b.read(17)? as f32 / 10.0;
            let n = b.read(4)?;
            let mut percentiles = Vec::new();
            for _ in 0..n {
                let pct = b.read(7)? as u8;
                percentiles.push((pct, b.read(17)? as f32 / 10.0));
            }
            let _fraction_bright = b.read(10)?;
            if w == 0 {
                out.maxscl = maxscl;
                out.average_maxrgb = average;
                out.percentiles = percentiles;
            }
        }
        if b.read(1)? == 1 {
            let (rows, cols) = (b.read(5)?, b.read(5)?);
            for _ in 0..rows * cols {
                b.read(4)?;
            }
        }
        for w in 0..windows {
            if b.read(1)? == 1 {
                let (kx, ky) = (b.read(12)? as f32 / 4095.0, b.read(12)? as f32 / 4095.0);
                let n = b.read(4)?;
                let mut anchors = Vec::new();
                for _ in 0..n {
                    anchors.push(b.read(10)? as f32 / 1023.0);
                }
                if w == 0 {
                    out.knee = Some((kx, ky));
                    out.bezier_anchors = anchors;
                }
            }
        }
        Some(out)
    }

    /// What the tone mapper uses of it.
    pub fn dynamic(&self) -> DynamicHdr {
        DynamicHdr {
            scene_peak_nits: self.maxscl.iter().cloned().fold(0.0, f32::max),
            scene_average_nits: self.average_maxrgb,
            target_display_nits: self.targeted_system_display_maximum_luminance as f32,
        }
    }
}

/// NAL units' payloads with emulation prevention bytes (00 00 03) removed.
#[doc(hidden)]
pub fn unescape(nal: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(nal.len());
    let mut zeros = 0;
    for &b in nal {
        if zeros >= 2 && b == 3 {
            zeros = 0;
            continue;
        }
        zeros = if b == 0 { zeros + 1 } else { 0 };
        out.push(b);
    }
    out
}

/// The NAL units of an access unit: length-prefixed (`length_size` bytes, MP4/Matroska) or Annex B (start codes).
#[doc(hidden)]
pub fn nal_units(sample: &[u8], length_size: usize) -> Vec<&[u8]> {
    let mut out = Vec::new();
    if sample.starts_with(&[0, 0, 1]) || sample.starts_with(&[0, 0, 0, 1]) {
        let mut starts = Vec::new();
        let mut i = 0;
        while i + 3 <= sample.len() {
            if sample[i..i + 3] == [0, 0, 1] {
                starts.push(i + 3);
                i += 3;
            } else {
                i += 1;
            }
        }
        for (k, &s) in starts.iter().enumerate() {
            let end = starts.get(k + 1).map_or(sample.len(), |&n| n - 3);
            let end = if end > s && sample[end - 1] == 0 { end - 1 } else { end };
            out.push(&sample[s..end.max(s)]);
        }
        return out;
    }
    let mut at = 0;
    while at + length_size <= sample.len() {
        let len = sample[at..at + length_size].iter().fold(0usize, |v, &b| (v << 8) | b as usize);
        at += length_size;
        if len == 0 || at + len > sample.len() {
            break;
        }
        out.push(&sample[at..at + len]);
        at += len;
    }
    out
}

/// HDR10+ metadata in a coded video sample, if it carries some: HEVC (`hevc` true) or H.264 SEI NAL units
/// (length-prefixed with `length_size` bytes, or Annex B), or AV1 metadata OBUs (`av1`).
pub fn hdr10plus_in_sample(sample: &[u8], codec: SampleCodec, length_size: usize) -> Option<Hdr10Plus> {
    let mut payloads = Vec::new();
    match codec {
        SampleCodec::Hevc | SampleCodec::H264 => {
            for nal in nal_units(sample, length_size.clamp(1, 4)) {
                let (sei, header) = match codec {
                    SampleCodec::Hevc => (nal.first().is_some_and(|b| (b >> 1) & 0x3f == 39), 2),
                    _ => (nal.first().is_some_and(|b| b & 0x1f == 6), 1),
                };
                if sei && nal.len() > header {
                    sei_t35(&unescape(&nal[header..]), &mut payloads);
                }
            }
        }
        SampleCodec::Av1 => av1_t35(sample, &mut payloads),
    }
    payloads.iter().find_map(|p| Hdr10Plus::parse_t35(p))
}

/// The SEI messages' T.35 payloads (payload type 4) of one SEI NAL's body (after its header).
fn sei_t35(body: &[u8], out: &mut Vec<Vec<u8>>) {
    let mut at = 0;
    let byte = |i: usize| body.get(i).copied();
    loop {
        if at + 2 > body.len() || body[at] == 0x80 {
            return;
        }
        let (mut kind, mut size) = (0usize, 0usize);
        while byte(at) == Some(0xFF) {
            kind += 255;
            at += 1;
        }
        let Some(k) = byte(at) else { return };
        kind += k as usize;
        at += 1;
        while byte(at) == Some(0xFF) {
            size += 255;
            at += 1;
        }
        let Some(s) = byte(at) else { return };
        size += s as usize;
        at += 1;
        if at + size > body.len() {
            return;
        }
        if kind == 4 {
            out.push(body[at..at + size].to_vec());
        }
        at += size;
    }
}

fn leb128(data: &[u8], at: &mut usize) -> Option<usize> {
    let mut v = 0usize;
    for i in 0..8 {
        let b = *data.get(*at)?;
        *at += 1;
        v |= ((b & 0x7f) as usize) << (7 * i);
        if b & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// AV1 metadata OBUs (type 5) of metadata_type 4 (ITU-T T.35).
fn av1_t35(sample: &[u8], out: &mut Vec<Vec<u8>>) {
    let mut at = 0;
    while at < sample.len() {
        let header = sample[at];
        let kind = (header >> 3) & 0xf;
        let extension = header & 4 != 0;
        let has_size = header & 2 != 0;
        at += 1 + usize::from(extension);
        let size = if has_size {
            match leb128(sample, &mut at) {
                Some(s) => s,
                None => return,
            }
        } else {
            sample.len().saturating_sub(at)
        };
        if at + size > sample.len() {
            return;
        }
        if kind == 5 {
            let mut m = at;
            if leb128(sample, &mut m) == Some(4) && m < at + size {
                out.push(sample[m..at + size].to_vec());
            }
        }
        at += size;
    }
}

/// (stage 18) The dynamic metadata of a coded video sample that tone mapping uses: HDR10+'s (as
/// [`hdr10plus_in_sample`]), else a Dolby Vision RPU's level 1 (its scene's brightest and average light): an HEVC
/// RPU NAL unit (type 62, profiles 5, 7, 8) or AV1's (profile 10: an ITU-T T.35 metadata OBU of Dolby's).
pub fn dynamic_in_sample(sample: &[u8], codec: SampleCodec, length_size: usize) -> Option<DynamicHdr> {
    if let Some(h) = hdr10plus_in_sample(sample, codec, length_size) {
        return Some(h.dynamic());
    }
    match codec {
        SampleCodec::Hevc => nal_units(sample, length_size.clamp(1, 4))
            .into_iter()
            .filter(|nal| nal.len() > 2 && (nal[0] >> 1) & 0x3f == 62)
            .find_map(|nal| dolby_vision_rpu(&unescape(&nal[2..]))),
        SampleCodec::Av1 => {
            let mut payloads = Vec::new();
            av1_t35(sample, &mut payloads);
            payloads.iter().find_map(|p| dolby_vision_t35(p))
        }
        SampleCodec::H264 => None,
    }
}

impl Bits<'_> {
    /// An unsigned Exp-Golomb code.
    fn ue(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.read(1)? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        Some(((1u64 << zeros) - 1 + self.read(zeros)? as u64) as u32)
    }

    /// A signed Exp-Golomb code (only its length matters here).
    fn se(&mut self) -> Option<()> {
        self.ue().map(|_| ())
    }

    /// EMDF's variable_bits(n) (ETSI TS 102 366 Annex H).
    fn variable_bits(&mut self, n: u32) -> Option<u32> {
        let mut value = 0u32;
        loop {
            value = value.checked_add(self.read(n)?)?;
            if self.read(1)? == 0 {
                return Some(value);
            }
            value = value.checked_shl(n)?.checked_add(1 << n)?;
        }
    }
}

/// (stage 18) A Dolby Vision RPU in an AV1 ITU-T T.35 message (from its country code on: 0xB5, Dolby's provider
/// code 0x003B, provider-oriented code 0x00000800, then an EMDF container of payload id 256 holding the RPU): its
/// level 1 metadata.
pub fn dolby_vision_t35(payload: &[u8]) -> Option<DynamicHdr> {
    if payload.len() < 8 || payload[0] != 0xB5 || payload[1..3] != [0x00, 0x3B] || payload[3..7] != [0, 0, 8, 0] {
        return None;
    }
    let mut b = Bits { data: &payload[7..], at: 0 };
    let _version = b.read(2)?;
    let _key = b.read(3)?;
    let mut id = b.read(5)?;
    if id == 31 {
        id += b.variable_bits(5)?;
    }
    if id != 256 {
        return None;
    }
    // (emdf_payload_config)
    let sample_offset = b.read(1)? == 1;
    if sample_offset {
        b.read(12)?;
    }
    if b.read(1)? == 1 {
        b.variable_bits(11)?;
    }
    if b.read(1)? == 1 {
        b.variable_bits(2)?;
    }
    if b.read(1)? == 1 {
        b.read(8)?;
    }
    if b.read(1)? == 0 {
        let aligned = !sample_offset && b.read(1)? == 1;
        if aligned {
            b.read(2)?;
        }
        if sample_offset || aligned {
            b.read(7)?;
        }
    }
    // (the payload's bytes follow at once, not aligned to a byte)
    let size = b.variable_bits(8)? as usize;
    let rpu = (0..size).map(|_| b.read(8).map(|v| v as u8)).collect::<Option<Vec<u8>>>()?;
    dolby_vision_rpu(&rpu)
}

/// (stage 18) A Dolby Vision RPU's level 1 metadata (its scene's light: the brightest and the average, as PQ codes
/// of 12 bits) as the tone mapper takes it. `rpu`: from its prefix byte 0x19 on (or without it), emulation
/// prevention removed. None where it has no display management metadata or no level 1 block.
pub fn dolby_vision_rpu(rpu: &[u8]) -> Option<DynamicHdr> {
    let rpu = rpu.strip_prefix(&[0x19]).unwrap_or(rpu);
    let mut b = Bits { data: rpu, at: 0 };
    if b.read(6)? != 2 {
        return None;
    }
    let format = b.read(11)?;
    let _profile = b.read(4)?;
    let _level = b.read(4)?;
    if b.read(1)? == 0 {
        // (no sequence information: nothing to read the mapping by)
        return None;
    }
    let _explicit_filter = b.read(1)?;
    let coefficient_type = b.read(2)?;
    let denominator = if coefficient_type == 0 { b.ue()? } else { 0 };
    if denominator > 32 {
        return None;
    }
    let _normalized = b.read(2)?;
    let _full_range = b.read(1)?;
    let (mut bl_depth, mut residual) = (8, false);
    if format & 0x700 == 0 {
        bl_depth = b.ue()?.checked_add(8)?;
        let _el_depth = b.ue()?;
        let _vdr_depth = b.ue()?;
        b.read(1 + 3 + 1)?;
        residual = b.read(1)? == 0;
    }
    if bl_depth > 16 {
        return None;
    }
    let dm_present = b.read(1)? == 1;
    if !dm_present {
        return None;
    }
    // (a coefficient: an integer part and a fraction of `denominator` bits, or a 32-bit float)
    let coefficient = |b: &mut Bits| -> Option<()> {
        if coefficient_type == 0 {
            b.se()?;
            b.read(denominator)?;
        } else {
            b.read(32)?;
        }
        Some(())
    };
    if b.read(1)? == 1 {
        // (use_prev_vdr_rpu_flag: the mapping is a previous RPU's)
        b.ue()?;
    } else {
        let _id = b.ue()?;
        let _space = b.ue()?;
        let _chroma = b.ue()?;
        let mut pieces = [0u32; 3];
        for p in &mut pieces {
            let pivots = b.ue()?.checked_add(2)?;
            if pivots > 9 {
                return None;
            }
            for _ in 0..pivots {
                b.read(bl_depth)?;
            }
            *p = pivots - 1;
        }
        if residual {
            // (profile 7's enhancement layer: its NLQ syntax isn't read; its RPUs give no level 1 here)
            return None;
        }
        let x = b.ue()?;
        let y = b.ue()?;
        if x > 0 || y > 0 {
            // (partitions: no profile in use has them)
            return None;
        }
        // rpu_data_mapping
        for &n in &pieces {
            for piece in 0..n {
                match b.ue()? {
                    0 => {
                        let order = b.ue()?.checked_add(1)?;
                        if order > 3 {
                            return None;
                        }
                        let linear = order == 1 && b.read(1)? == 1;
                        if linear {
                            // (the value at the piece's start; the last piece's end too)
                            coefficient(&mut b)?;
                            if piece + 1 == n {
                                coefficient(&mut b)?;
                            }
                        } else {
                            for _ in 0..=order {
                                coefficient(&mut b)?;
                            }
                        }
                    }
                    1 => {
                        let order = b.read(2)?.checked_add(1)?;
                        coefficient(&mut b)?;
                        for _ in 0..order * 7 {
                            coefficient(&mut b)?;
                        }
                    }
                    _ => return None,
                }
            }
        }
    }
    // vdr_dm_data_payload: ids, the matrices, the signal, the source display, then the extension blocks
    b.ue()?;
    b.ue()?;
    b.ue()?;
    b.read(16 * 9)?;
    b.read(32 * 3)?;
    b.read(16 * 9)?;
    b.read(16 * 3)?;
    b.read(32)?;
    b.read(5 + 2 + 2 + 2)?;
    b.read(12 + 12 + 10)?;
    let blocks = b.ue()?;
    if blocks == 0 {
        return None;
    }
    while !b.at.is_multiple_of(8) {
        b.read(1)?;
    }
    for _ in 0..blocks {
        let length = b.ue()? as usize;
        let level = b.read(8)?;
        let start = b.at;
        if level == 1 {
            let _min = b.read(12)?;
            let max = b.read(12)?;
            let average = b.read(12)?;
            let nits = |code: u32| super::cpu::pq_to_nits(code as f32 / 4095.0);
            return Some(DynamicHdr {
                scene_peak_nits: nits(max),
                scene_average_nits: nits(average),
                target_display_nits: 0.0,
            });
        }
        b.at = start.checked_add(length.checked_mul(8)?)?;
    }
    None
}

/// The codec of a sample [`hdr10plus_in_sample`] looks into.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SampleCodec {
    H264,
    Hevc,
    Av1,
}

/// A Dolby Vision configuration record (ETSI/Dolby's `dvcC`/`dvvC`/`dvwC` box: the decoder configuration).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DolbyVisionConfig {
    pub version: (u8, u8),
    pub profile: u8,
    pub level: u8,
    pub rpu_present: bool,
    pub el_present: bool,
    pub bl_present: bool,
    /// dv_bl_signal_compatibility_id: 0 none (IPT), 1 HDR10, 2 SDR, 4 HLG, 6 BT.2100 PQ (Blu-ray).
    pub bl_compatibility: u8,
}

/// How a Dolby Vision stream is played ([`DolbyVisionConfig::playback`]).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DolbyVisionPlayback {
    /// By the device's Dolby Vision decoder (`video/dolby-vision`): its output's colours as it says them.
    DolbyVisionDecoder,
    /// Its base layer by an ordinary decoder of `mime` (HEVC, AVC, AV1), in these colours (the Dolby Vision
    /// enhancement and dynamic metadata ignored: the base is a complete HDR10/HLG/SDR picture of its own).
    BaseLayer { mime: &'static str, transfer: ColorTransfer, primaries: ColorPrimaries, matrix: YCbCrMatrix },
    /// Not playable here without a Dolby Vision decoder: the base isn't a picture any other decoder shows right
    /// (profile 5's IPT-PQ-c2, or no base layer).
    Unsupported(&'static str),
}

impl DolbyVisionConfig {
    /// The record's 24 leading bytes read (none if too short).
    pub fn parse(record: &[u8]) -> Option<DolbyVisionConfig> {
        if record.len() < 5 {
            return None;
        }
        let bits = u16::from_be_bytes([record[2], record[3]]);
        Some(DolbyVisionConfig {
            version: (record[0], record[1]),
            profile: (bits >> 9) as u8,
            level: ((bits >> 3) & 0x3f) as u8,
            rpu_present: bits & 4 != 0,
            el_present: bits & 2 != 0,
            bl_present: bits & 1 != 0,
            bl_compatibility: record[4] >> 4,
        })
    }

    /// The record of a profile and level as MediaCodec names them (MediaCodecInfo.CodecProfileLevel's
    /// DolbyVisionProfile* bit flags), for streams the container described only so (compatibility guessed as the
    /// profile's usual: 8 → HDR10).
    pub fn from_media_codec_profile(profile_flag: i32) -> Option<DolbyVisionConfig> {
        let profile = match profile_flag {
            0x1 => 0,
            0x2 => 1,
            0x4 => 2,
            0x8 => 3,
            0x10 => 4,
            0x20 => 5,
            0x40 => 6,
            0x80 => 7,
            0x100 => 8,
            0x200 => 9,
            0x400 => 10,
            _ => return None,
        };
        let compatibility = match profile {
            8 | 7 => 1,
            9 => 2,
            _ => 0,
        };
        Some(DolbyVisionConfig {
            version: (1, 0),
            profile,
            level: 0,
            rpu_present: true,
            el_present: profile == 7,
            bl_present: true,
            bl_compatibility: compatibility,
        })
    }

    /// The codec its base layer is (profiles 8, 7, 5, 4: HEVC; 9: AVC; 10: AV1).
    pub fn base_mime(&self) -> Option<&'static str> {
        match self.profile {
            4..=8 => Some("video/hevc"),
            9 => Some("video/avc"),
            10 => Some("video/av01"),
            _ => None,
        }
    }

    /// (stage 17 V9) How an engine plays it, the same decision on every platform: `Ok(None)` by the Dolby Vision
    /// decoder (`has_dv_decoder`; its pictures' colours as it says them), `Ok(Some(colours))` its base layer by an
    /// ordinary decoder of [`base_mime`](DolbyVisionConfig::base_mime) (`has_decoder` says whether there is one)
    /// in these colours, `Err(why)` not playable here (profile 5 without a Dolby Vision decoder: a clear error,
    /// never wrong colours).
    #[allow(clippy::type_complexity)]
    pub fn decide(
        &self,
        has_dv_decoder: bool,
        has_decoder: impl Fn(&str) -> bool,
    ) -> Result<Option<(ColorTransfer, ColorPrimaries, YCbCrMatrix)>, String> {
        match self.playback(has_dv_decoder) {
            DolbyVisionPlayback::DolbyVisionDecoder => Ok(None),
            DolbyVisionPlayback::BaseLayer { mime, transfer, primaries, matrix } if has_decoder(mime) => {
                Ok(Some((transfer, primaries, matrix)))
            }
            DolbyVisionPlayback::BaseLayer { mime, .. } => {
                Err(format!("no {mime} decoder for this Dolby Vision stream's base layer"))
            }
            DolbyVisionPlayback::Unsupported(why) => Err(why.into()),
        }
    }

    /// How it plays, `has_dv_decoder`: whether the device has a Dolby Vision decoder for it.
    pub fn playback(&self, has_dv_decoder: bool) -> DolbyVisionPlayback {
        if has_dv_decoder {
            return DolbyVisionPlayback::DolbyVisionDecoder;
        }
        let Some(mime) = self.base_mime().filter(|_| self.bl_present) else {
            return DolbyVisionPlayback::Unsupported(
                "this Dolby Vision profile has no base layer another decoder plays, and the device has no Dolby \
                 Vision decoder",
            );
        };
        let (transfer, primaries, matrix) = match self.bl_compatibility {
            1 | 6 => (ColorTransfer::Pq, ColorPrimaries::Bt2020, YCbCrMatrix::Bt2020),
            4 => (ColorTransfer::Hlg, ColorPrimaries::Bt2020, YCbCrMatrix::Bt2020),
            2 => (ColorTransfer::Sdr, ColorPrimaries::Bt709, YCbCrMatrix::Bt709),
            _ => {
                return DolbyVisionPlayback::Unsupported(
                    "Dolby Vision profile 5 (or 10.0: IPT colour, no HDR10/HLG/SDR-compatible base) needs a Dolby Vision \
                     decoder, which this device doesn't have",
                );
            }
        };
        DolbyVisionPlayback::BaseLayer { mime, transfer, primaries, matrix }
    }
}

/// (stage 18) Dynamic metadata written the way encoders and muxers write it, for tests (this crate's and the
/// engines'): HDR10+'s T.35 payloads, Dolby Vision RPUs and AV1 profile 10's T.35 OBUs.
#[doc(hidden)]
pub mod craft {
    struct Writer {
        bytes: Vec<u8>,
        bits: usize,
    }

    impl Writer {
        fn put(&mut self, n: u32, v: u32) {
            for i in (0..n).rev() {
                if self.bits.is_multiple_of(8) {
                    self.bytes.push(0);
                }
                let last = self.bytes.len() - 1;
                self.bytes[last] |= (((v >> i) & 1) as u8) << (7 - self.bits % 8);
                self.bits += 1;
            }
        }
    }

    /// An HDR10+ T.35 payload of one window: maxscl (in 0.1 cd/m²), average, one percentile, a knee and 2 anchors.
    pub fn hdr10plus_payload(maxscl: [u32; 3]) -> Vec<u8> {
        let mut w = Writer { bytes: vec![0xB5, 0x00, 0x3C, 0x00, 0x01], bits: 40 };
        w.put(8, 4);
        w.put(8, 1);
        w.put(2, 1);
        w.put(27, 400);
        w.put(1, 0);
        for m in maxscl {
            w.put(17, m);
        }
        w.put(17, 1000);
        w.put(4, 1);
        w.put(7, 99);
        w.put(17, 3000);
        w.put(10, 0);
        w.put(1, 0);
        w.put(1, 1);
        w.put(12, 2048);
        w.put(12, 1024);
        w.put(4, 2);
        w.put(10, 512);
        w.put(10, 1023);
        w.put(1, 0);
        w.bytes
    }

    impl Writer {
        fn ue(&mut self, v: u32) {
            let n = 32 - (v + 1).leading_zeros();
            self.put(n - 1, 0);
            self.put(n, v + 1);
        }
        fn se(&mut self, v: i32) {
            self.ue(if v > 0 { 2 * v as u32 - 1 } else { (-2 * v) as u32 });
        }
        fn align(&mut self) {
            while !self.bits.is_multiple_of(8) {
                self.put(1, 0);
            }
        }
    }

    /// (stage 18) A Dolby Vision RPU as tests/media/make-advanced.sh writes them (profile 8's matrices, a 10-bit
    /// base, an identity mapping of `pieces` polynomial pieces, the last `linear` an interpolation), its prefix byte
    /// 0x19 first, a level 1 block of (min, max, average) PQ codes: what an HEVC RPU NAL unit (escaped) or an AV1
    /// T.35 EMDF container holds.
    pub fn dolby_vision_rpu_bytes(l1: (u32, u32, u32), pieces: u32, linear: bool) -> Vec<u8> {
        let mut w = Writer { bytes: vec![0x19], bits: 8 };
        w.put(6, 2);
        w.put(11, 18);
        w.put(4, 1);
        w.put(4, 0);
        w.put(1, 1);
        w.put(1, 0);
        w.put(2, 0);
        w.ue(23);
        w.put(2, 1);
        w.put(1, 0);
        w.ue(2);
        w.ue(2);
        w.ue(4);
        w.put(1, 0);
        w.put(3, 0);
        w.put(1, 0);
        w.put(1, 1);
        w.put(1, 1);
        w.put(1, 0);
        w.ue(0);
        w.ue(0);
        w.ue(0);
        for _ in 0..3 {
            w.ue(pieces - 1);
            for p in 0..=pieces {
                w.put(10, 1023 * p / pieces);
            }
        }
        w.ue(0);
        w.ue(0);
        for _ in 0..3 {
            for piece in 0..pieces {
                w.ue(0);
                w.ue(0);
                let interpolated = linear && piece + 1 == pieces;
                w.put(1, u32::from(interpolated));
                w.se(0);
                w.put(23, 0);
                w.se(1);
                w.put(23, 0);
            }
        }
        w.ue(0);
        w.ue(0);
        w.ue(1);
        for v in [9574, 0, 13802, 9574, -1540, -5348, 9574, 17610, 0i32] {
            w.put(16, v as u32 & 0xFFFF);
        }
        for v in [16777216u32, 134217728, 134217728] {
            w.put(32, v);
        }
        for v in [7222u32, 8771, 390, 2654, 12430, 1300, 0, 422, 15962] {
            w.put(16, v);
        }
        w.put(16, 65535);
        w.put(16, 0);
        w.put(16, 0);
        w.put(32, 0);
        w.put(5, 12);
        w.put(2, 0);
        w.put(2, 0);
        w.put(2, 1);
        w.put(12, 7);
        w.put(12, 3079);
        w.put(10, 42);
        // (two blocks: a level 2 (skipped by its length) before the level 1)
        w.ue(2);
        w.align();
        w.ue(11);
        w.put(8, 2);
        w.put(32, 0xDEAD_BEEF);
        w.put(32, 0);
        w.put(24, 0);
        w.ue(5);
        w.put(8, 1);
        w.put(12, l1.0);
        w.put(12, l1.1);
        w.put(12, l1.2);
        w.put(4, 0);
        w.align();
        w.bytes
    }

    /// An AV1 metadata OBU of Dolby's T.35 message holding `rpu` (without its prefix) in an EMDF container, as
    /// dovi_tool and SVT-AV1 write it.
    pub fn dolby_vision_obu(rpu: &[u8]) -> Vec<u8> {
        let rpu = &rpu[1..];
        let mut w = Writer { bytes: vec![0xB5, 0x00, 0x3B, 0x00, 0x00, 0x08, 0x00], bits: 56 };
        w.put(2, 0);
        w.put(3, 6);
        w.put(5, 31);
        // (variable_bits(5) of 225: 256 - 31)
        w.put(5, 6);
        w.put(1, 1);
        w.put(5, 1);
        w.put(1, 0);
        w.put(4, 0);
        w.put(1, 1);
        // (payload size, variable_bits(8))
        let n = rpu.len() as u32;
        if n < 256 {
            w.put(8, n);
            w.put(1, 0);
        } else {
            w.put(8, (n - 256) >> 8);
            w.put(1, 1);
            w.put(8, (n - 256) & 0xFF);
            w.put(1, 0);
        }
        for &byte in rpu {
            w.put(8, byte as u32);
        }
        // (emdf_payload_id 0 ends the payloads; protection: primary length 1, secondary 0, its 8 bits)
        w.put(5, 0);
        w.put(2, 1);
        w.put(2, 0);
        w.put(8, 0);
        w.align();
        let t35 = w.bytes;
        let mut obu = vec![(5 << 3) | 2];
        // (metadata_type, the message, the OBU's trailing bits)
        let size = t35.len() + 2;
        assert!(size < 16384);
        if size < 128 {
            obu.push(size as u8);
        } else {
            obu.extend_from_slice(&[(size & 0x7F) as u8 | 0x80, (size >> 7) as u8]);
        }
        obu.push(4);
        obu.extend_from_slice(&t35);
        obu.push(0x80);
        obu
    }
}

#[cfg(test)]
mod tests {
    use super::craft::*;
    use super::*;

    #[test]
    fn hdr10plus_is_read_from_t35_sei_and_obus() {
        let payload = hdr10plus_payload([8000, 6000, 4000]);
        let parsed = Hdr10Plus::parse_t35(&payload).expect("HDR10+");
        assert_eq!(parsed.targeted_system_display_maximum_luminance, 400);
        assert_eq!(parsed.maxscl, [800.0, 600.0, 400.0]);
        assert_eq!(parsed.percentiles, vec![(99, 300.0)]);
        assert_eq!(parsed.bezier_anchors.len(), 2);
        assert_eq!(parsed.dynamic().scene_peak_nits, 800.0);
        // HEVC: a prefix SEI NAL (type 39) holding it, length-prefixed, beside a slice.
        let mut sei = vec![39 << 1, 1, 4, payload.len() as u8];
        sei.extend_from_slice(&payload);
        sei.push(0x80);
        let mut sample = (sei.len() as u32).to_be_bytes().to_vec();
        sample.extend_from_slice(&sei);
        sample.extend_from_slice(&[0, 0, 0, 3, 2, 1, 0xAA]);
        assert_eq!(hdr10plus_in_sample(&sample, SampleCodec::Hevc, 4).map(|h| h.maxscl[0]), Some(800.0));
        // AV1: a metadata OBU (type 5, with a size) of metadata_type 4.
        let mut obu = vec![(5 << 3) | 2, (payload.len() + 1) as u8, 4];
        obu.extend_from_slice(&payload);
        assert_eq!(hdr10plus_in_sample(&obu, SampleCodec::Av1, 0).map(|h| h.maxscl[1]), Some(600.0));
        assert!(hdr10plus_in_sample(&[0, 0, 0, 2, 2, 1], SampleCodec::Hevc, 4).is_none());
    }

    #[test]
    fn hdr10plus_is_read_from_what_x265_writes() {
        // (tests/video/make-hdr10plus.sh: x265's SEI of maxscl 8000/6000/4000 tenths of cd/m², a 400 cd/m² target)
        let stream = include_bytes!("../../tests/video/hdr10plus.hevc");
        let h = hdr10plus_in_sample(stream, SampleCodec::Hevc, 4).expect("x265's HDR10+ SEI");
        assert_eq!(h.maxscl, [800.0, 600.0, 400.0]);
        assert_eq!(h.targeted_system_display_maximum_luminance, 400);
        assert_eq!(h.average_maxrgb, 100.0);
        assert_eq!(h.dynamic().scene_peak_nits, 800.0);
    }

    #[test]
    fn dolby_vision_level_1_is_read_from_hevc_and_av1_rpus() {
        for (pieces, linear) in [(1, false), (2, true), (4, false)] {
            let rpu = dolby_vision_rpu_bytes((0, 3079, 1500), pieces, linear);
            let d = dolby_vision_rpu(&rpu).expect("level 1");
            assert!((d.scene_peak_nits - 1000.0).abs() < 15.0, "{d:?}");
            assert!((d.scene_average_nits - 22.3).abs() < 0.5, "{d:?}");
            // HEVC: a length-prefixed RPU NAL unit (type 62), emulation prevention added.
            let mut nal = vec![0x7C, 0x01];
            let mut zeros = 0;
            for &b in &rpu {
                if zeros >= 2 && b <= 3 {
                    nal.push(3);
                    zeros = 0;
                }
                nal.push(b);
                zeros = if b == 0 { zeros + 1 } else { 0 };
            }
            let mut sample = vec![0, 0, 0, 3, 2, 1, 0xAA];
            sample.extend_from_slice(&(nal.len() as u32).to_be_bytes());
            sample.extend_from_slice(&nal);
            assert_eq!(dynamic_in_sample(&sample, SampleCodec::Hevc, 4), Some(d));
            // AV1: profile 10's T.35 OBU.
            let obu = dolby_vision_obu(&rpu);
            assert_eq!(dynamic_in_sample(&obu, SampleCodec::Av1, 0), Some(d));
        }
        // (HDR10+ comes first where a sample has both; damage reads as nothing)
        let rpu = dolby_vision_rpu_bytes((0, 2000, 1000), 1, false);
        assert!(dolby_vision_rpu(&rpu[..rpu.len() - 4]).is_none());
        assert!(dolby_vision_rpu(&[0x19, 0x08]).is_none());
        let real = dolby_vision_rpu(&rpu).unwrap().scene_peak_nits;
        assert!((real - 82.1).abs() < 0.5, "{real}");
    }

    #[test]
    fn dolby_vision_plays_its_compatible_base_or_says_it_cannot() {
        // profile 8, level 6, rpu+bl, compatibility 1 (HDR10)
        let bits: u16 = (8 << 9) | (6 << 3) | 4 | 1;
        let rec = [1, 0, (bits >> 8) as u8, bits as u8, 1 << 4];
        let c = DolbyVisionConfig::parse(&rec).unwrap();
        assert_eq!((c.profile, c.level, c.bl_compatibility, c.el_present), (8, 6, 1, false));
        assert!(matches!(
            c.playback(false),
            DolbyVisionPlayback::BaseLayer { mime: "video/hevc", transfer: ColorTransfer::Pq, .. }
        ));
        assert_eq!(c.playback(true), DolbyVisionPlayback::DolbyVisionDecoder);
        let hlg = DolbyVisionConfig { bl_compatibility: 4, ..c };
        assert!(matches!(hlg.playback(false), DolbyVisionPlayback::BaseLayer { transfer: ColorTransfer::Hlg, .. }));
        let p5 = DolbyVisionConfig { profile: 5, bl_compatibility: 0, ..c };
        assert!(matches!(p5.playback(false), DolbyVisionPlayback::Unsupported(_)));
        let p10 = DolbyVisionConfig { profile: 10, bl_compatibility: 1, ..c };
        assert!(matches!(p10.playback(false), DolbyVisionPlayback::BaseLayer { mime: "video/av01", .. }));
        let p9 = DolbyVisionConfig::from_media_codec_profile(0x200).unwrap();
        assert!(matches!(
            p9.playback(false),
            DolbyVisionPlayback::BaseLayer { mime: "video/avc", transfer: ColorTransfer::Sdr, .. }
        ));
    }
}
