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
                    "Dolby Vision profile 5 (IPT colour, no HDR10/SDR base) needs a Dolby Vision decoder, which this \
                     device doesn't have",
                );
            }
        };
        DolbyVisionPlayback::BaseLayer { mime, transfer, primaries, matrix }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    pub(crate) fn hdr10plus_payload(maxscl: [u32; 3]) -> Vec<u8> {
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
