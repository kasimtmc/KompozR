//! The sound codecs KompozR decodes itself and one decoder over them: Opus, Vorbis, FLAC and MPEG audio Layers I,
//! II and III by the program's codec libraries (the media-codecs unit: kompoz-media-codec-opus, -vorbis, -flac,
//! -mp3), PCM here. Every decoder gives interleaved `f32` samples in the WAVE order of channels.

use crate::types::ExtensionRendererMode;
// (stage 20) The codecs are the media-codecs unit's contract's (kompoz-media-codec), named here as before.
pub use kompoz_media_codec::{PcmFormat, SoundCodec};

/// Whether the platform's decoders or ours play a sound of `mime` under `mode` (the rules of the pictures': ours
/// where the platform has none, ours first with `PREFER`, never with `OFF`), the platform's decoding it or not.
pub fn uses_ours_for_sound(mode: ExtensionRendererMode, mime: &str, platform: bool) -> bool {
    mode.uses_ours(platform, decodes_sound_mime(mime))
}

/// Whether KompozR decodes a sound of a MIME type itself (a sound track's `playable` where the platform doesn't).
pub fn decodes_sound_mime(mime: &str) -> bool {
    SoundCodec::of_mime(mime).is_some_and(SoundCodec::decodes)
}

/// Why a sound decoder can't be made, or a packet decoded.
pub type SoundError = String;

enum Inner {
    /// A codec library's decoder (Opus, Vorbis, FLAC, MPEG audio).
    Codec(Box<dyn kompoz_media_codec::SoundDecoder>),
    Pcm(PcmFormat),
    /// (stage 18) Samples decoded elsewhere (the web's decoding worker): [`SoundDecoder::decoded`]'s packets.
    Decoded,
}

/// `OpusHead` of mapping family 0 (one or two channels) for a stream of `rate` and `channels`.
fn opus_head(rate: u32, channels: usize) -> Vec<u8> {
    let mut head = b"OpusHead".to_vec();
    head.extend([1, channels.clamp(1, 2) as u8]);
    head.extend(0u16.to_le_bytes());
    head.extend(rate.max(1).to_le_bytes());
    head.extend(0i16.to_le_bytes());
    head.push(0);
    head
}

/// (stage 18) A FLAC configuration made of what a platform says of a stream whose metadata it keeps none of
/// (Windows' FLAC source: a type of rate, channels and bits per sample, no user data): `fLaC` and a STREAMINFO of
/// those, its block sizes the format's whole range, its length and MD5 unknown. Each frame's header says its block
/// size and, nearly always, its rate and bits; this STREAMINFO is read only where a header refers to it for them.
/// None where they can't be FLAC's (a rate past 2^20 - 1 Hz, 1 to 8 channels, 4 to 32 bits).
pub fn flac_config(rate: u32, channels: usize, bits: u32) -> Option<Vec<u8>> {
    if rate == 0 || rate >= 1 << 20 || !(1..=8).contains(&channels) || !(4..=32).contains(&bits) {
        return None;
    }
    let mut c = b"fLaC\x80\x00\x00\x22".to_vec();
    c.extend(16u16.to_be_bytes()); // (min block)
    c.extend(u16::MAX.to_be_bytes()); // (max block)
    c.extend([0; 6]); // (min and max frame: unknown)
    let packed = (rate as u64) << 44 | ((channels as u64 - 1) << 41) | ((bits as u64 - 1) << 36);
    c.extend(packed.to_be_bytes());
    c.extend([0; 16]); // (MD5: not computed)
    Some(c)
}

/// A Vorbis comment header without comments (what a stream's two other headers are completed with).
const EMPTY_VORBIS_COMMENT: &[u8] = b"\x03vorbis\0\0\0\0\0\0\0\0\x01";

/// [`SoundDecoder::new`]'s configuration of `codec` from what a platform's description of a stream keeps of it —
/// `blobs`: Media Foundation's `MF_MT_USER_DATA` alone, Media3's `Format.initializationData` (Vorbis's
/// identification and setup headers apart, its comment header left out), a container's codec private data — and its
/// rate and channels; none: it can't be made. Opus: its `OpusHead` (else one made of the rate and channels, one or two
/// of them); Vorbis: its headers Xiph-laced, one after another or two of three; FLAC: `fLaC` and its metadata blocks,
/// or STREAMINFO alone (its block header added); MPEG audio and PCM: nothing; (stage 21) ALAC: its magic cookie;
/// Monkey's Audio: the file's header from its `MAC `; WavPack and DSD: nothing.
pub fn decoder_config(codec: SoundCodec, blobs: &[&[u8]], rate: u32, channels: usize) -> Option<Vec<u8>> {
    let first = blobs.first().copied().unwrap_or(&[]);
    let find = |data: &[u8], needle: &[u8]| data.windows(needle.len()).position(|w| w == needle);
    match codec {
        SoundCodec::Opus => match find(first, b"OpusHead") {
            Some(at) => Some(first[at..].to_vec()),
            None => (1..=2).contains(&channels).then(|| opus_head(rate, channels)),
        },
        SoundCodec::Vorbis => {
            if let [id, setup] = blobs
                && id.starts_with(b"\x01vorbis")
                && setup.starts_with(b"\x05vorbis")
            {
                return Some(crate::software_video::xiph_lace(&[id, EMPTY_VORBIS_COMMENT, setup]));
            }
            if first.first() == Some(&2) && crate::software_video::xiph_unlace(first).is_some_and(|p| p.len() == 3) {
                return Some(first.to_vec());
            }
            let (a, b, c) = (find(first, b"\x01vorbis")?, find(first, b"\x03vorbis")?, find(first, b"\x05vorbis")?);
            (a < b && b < c).then(|| crate::software_video::xiph_lace(&[&first[a..b], &first[b..c], &first[c..]]))
        }
        SoundCodec::Flac => {
            if let Some(at) = find(first, b"fLaC") {
                return Some(first[at..].to_vec());
            }
            let mut config = b"fLaC".to_vec();
            match first.len() {
                // (STREAMINFO's 34 bytes alone: its block header added, the last block)
                34 => config.extend([0x80, 0, 0, 34]),
                n if n >= 38 && first[0] & 0x7F == 0 => {}
                _ => return None,
            }
            config.extend_from_slice(first);
            Some(config)
        }
        SoundCodec::Mpeg { .. } | SoundCodec::Pcm(_) => Some(Vec::new()),
        // (stage 21) ALAC: its magic cookie (whatever wraps it: the decoder finds it); Monkey's Audio: the file's
        // header; WavPack and DSD: nothing
        SoundCodec::Alac => (!first.is_empty()).then(|| first.to_vec()),
        SoundCodec::Ape => find(first, b"MAC ").map(|at| first[at..].to_vec()),
        SoundCodec::WavPack | SoundCodec::Dsd => Some(Vec::new()),
    }
}

/// One decoder over KompozR's sound decoders: packets in, interleaved `f32` samples out (WAVE channel order).
pub struct SoundDecoder {
    inner: Inner,
    codec: SoundCodec,
    rate: u32,
    channels: usize,
}

impl std::fmt::Debug for SoundDecoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SoundDecoder({:?}, {} Hz, {} channels)", self.codec, self.rate, self.channels)
    }
}

impl SoundDecoder {
    /// A decoder of `codec` made with `config` (Opus: the `OpusHead` packet; Vorbis: its three headers Xiph-laced;
    /// FLAC: `fLaC` and its metadata blocks; MPEG audio and PCM: nothing), for a stream of `rate` and `channels` as
    /// the container says (what PCM and MPEG audio start from). PCM is decoded here, the others by the program's
    /// codec library of them (an error where none is linked).
    pub fn new(codec: SoundCodec, config: &[u8], rate: u32, channels: usize) -> Result<SoundDecoder, SoundError> {
        let inner = match codec {
            SoundCodec::Pcm(f) if f.valid() => Inner::Pcm(f),
            SoundCodec::Pcm(_) => return Err(format!("{} isn't decoded by this program", codec.mime())),
            _ => Inner::Codec(kompoz_media_codec::sound_decoder(codec, config, rate, channels)?),
        };
        let mut decoder = SoundDecoder { inner, codec, rate, channels: channels.max(1) };
        decoder.refresh();
        if decoder.rate == 0 && !matches!(codec, SoundCodec::Mpeg { .. }) {
            return Err("the stream's sample rate is unknown".into());
        }
        Ok(decoder)
    }

    /// (stage 18) A decoder of a stream's bytes as a platform hands them over, not one frame a packet (Windows'
    /// sources: FLAC's the file's bytes in pieces of its own size, its metadata first; MPEG audio's about a second of
    /// frames a piece), `config` [`SoundDecoder::new`]'s: each [`decode`](Self::decode) takes a piece and decodes
    /// the frames it completes. FLAC and MPEG audio (their codec libraries'); the others as [`new`](Self::new) makes
    /// them (their packets are framed).
    pub fn stream(codec: SoundCodec, config: &[u8], rate: u32, channels: usize) -> Result<SoundDecoder, SoundError> {
        let Some(inner) = kompoz_media_codec::sound_stream(codec, config, rate, channels) else {
            return SoundDecoder::new(codec, config, rate, channels);
        };
        let mut decoder = SoundDecoder { inner: Inner::Codec(inner?), codec, rate, channels: channels.max(1) };
        decoder.refresh();
        Ok(decoder)
    }

    /// Whether its packets are a stream's bytes, not one frame each ([`stream`](Self::stream)'s).
    pub fn takes_bytes(&self) -> bool {
        matches!(&self.inner, Inner::Codec(d) if d.takes_bytes())
    }

    /// (stage 18) A decoder of `codec`'s sound decoded elsewhere (the web's decoding worker decodes it off the page's
    /// thread): each packet is [`decoded_packet`]'s — the rate and channels of its samples, then the samples —, its
    /// samples given as they are, the rate and channels following them.
    pub fn decoded(codec: SoundCodec, rate: u32, channels: usize) -> SoundDecoder {
        SoundDecoder { inner: Inner::Decoded, codec, rate, channels: channels.max(1) }
    }

    /// The rate and channels as the decoder knows them now (MPEG audio: its last frame's).
    fn refresh(&mut self) {
        let (rate, channels) = match &self.inner {
            Inner::Codec(d) => d.format(),
            Inner::Pcm(_) | Inner::Decoded => (self.rate, self.channels),
        };
        if rate > 0 {
            self.rate = rate;
        }
        if channels > 0 {
            self.channels = channels;
        }
    }

    pub fn codec(&self) -> SoundCodec {
        self.codec
    }

    /// Samples a second (MPEG audio's may change from frame to frame; 0 before its first).
    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    /// One packet: its samples appended to `out`, interleaved; the number of sample frames.
    pub fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<usize, SoundError> {
        let n = match &mut self.inner {
            Inner::Codec(d) => d.decode(packet, out)?,
            Inner::Pcm(f) => pcm(*f, self.channels, packet, out),
            Inner::Decoded => {
                let Some((rate, channels, samples)) = of_decoded_packet(packet) else {
                    return Err("a decoded packet without its format".into());
                };
                self.rate = rate;
                self.channels = channels;
                out.reserve(samples.len() / 4);
                out.extend(samples.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)));
                samples.len() / 4 / channels
            }
        };
        self.refresh();
        Ok(n)
    }

    /// A lost packet of `frames` sample frames (Opus conceals it; the others give silence).
    pub fn conceal(&mut self, frames: usize, out: &mut Vec<f32>) -> usize {
        if let Inner::Codec(d) = &mut self.inner
            && let Some(n) = d.conceal(frames, out)
        {
            return n;
        }
        out.extend(std::iter::repeat_n(0.0, frames * self.channels));
        frames
    }

    /// Everything between packets forgotten (after a seek).
    pub fn reset(&mut self) {
        if let Inner::Codec(d) = &mut self.inner {
            d.reset();
        }
    }
}

/// (stage 18) A packet of samples decoded elsewhere, as [`SoundDecoder::decoded`] takes it: the rate and the channels
/// (u32 each, little-endian), then the interleaved samples (f32, little-endian).
pub fn decoded_packet(rate: u32, channels: usize, samples: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + 4 * samples.len());
    out.extend(rate.to_le_bytes());
    out.extend((channels as u32).to_le_bytes());
    for s in samples {
        out.extend(s.to_le_bytes());
    }
    out
}

/// A decoded packet's rate, channels (at least one) and samples' bytes (whole frames).
fn of_decoded_packet(packet: &[u8]) -> Option<(u32, usize, &[u8])> {
    let rate = u32::from_le_bytes(packet.get(..4)?.try_into().ok()?);
    let channels = u32::from_le_bytes(packet.get(4..8)?.try_into().ok()?) as usize;
    if rate == 0 || channels == 0 {
        return None;
    }
    let samples = &packet[8..];
    Some((rate, channels, &samples[..samples.len() / (4 * channels) * 4 * channels]))
}

/// PCM samples to floats.
fn pcm(format: PcmFormat, channels: usize, data: &[u8], out: &mut Vec<f32>) -> usize {
    let size = format.bytes();
    let frame = size * channels.max(1);
    let frames = data.len() / frame;
    out.reserve(frames * channels);
    for s in data[..frames * frame].chunks_exact(size) {
        out.push(match format {
            PcmFormat::Int { bits, bytes, big_endian, signed } => {
                let mut v: u32 = 0;
                for i in 0..usize::from(bytes) {
                    let b = if big_endian { s[i] } else { s[usize::from(bytes) - 1 - i] };
                    v = (v << 8) | u32::from(b);
                }
                let total = u32::from(bytes) * 8;
                // (the sample in the top bits of an i32)
                let mut x = (v << (32 - total)) as i32;
                if !signed {
                    x = (x as u32 ^ 0x8000_0000) as i32;
                }
                let _ = bits;
                x as f32 / 2_147_483_648.0
            }
            PcmFormat::Float { bits: 32, big_endian } => {
                let b = [s[0], s[1], s[2], s[3]];
                if big_endian { f32::from_be_bytes(b) } else { f32::from_le_bytes(b) }
            }
            PcmFormat::Float { big_endian, .. } => {
                let b: [u8; 8] = s.try_into().unwrap_or([0; 8]);
                (if big_endian { f64::from_be_bytes(b) } else { f64::from_le_bytes(b) }) as f32
            }
            PcmFormat::ALaw => alaw(s[0]),
            PcmFormat::MuLaw => mulaw(s[0]),
        });
    }
    frames
}

/// G.711 A-law (ITU-T G.711 table 1a) to a float.
fn alaw(b: u8) -> f32 {
    let a = b ^ 0x55;
    let exponent = (a >> 4) & 7;
    let mantissa = i32::from(a & 15);
    let mut v = if exponent == 0 { (mantissa << 4) + 8 } else { ((mantissa << 4) + 0x108) << (exponent - 1) };
    if a & 0x80 == 0 {
        v = -v;
    }
    v as f32 / 32768.0
}

/// G.711 µ-law (ITU-T G.711 table 2a) to a float.
fn mulaw(b: u8) -> f32 {
    let u = !b;
    let exponent = (u >> 4) & 7;
    let mantissa = i32::from(u & 15);
    let v = (((mantissa << 3) + 0x84) << exponent) - 0x84;
    (if u & 0x80 != 0 { -v } else { v }) as f32 / 32768.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm_formats_come_out_as_floats() {
        let mut out = Vec::new();
        let s16 = PcmFormat::Int { bits: 16, bytes: 2, big_endian: false, signed: true };
        assert_eq!(pcm(s16, 2, &[0x00, 0x40, 0x00, 0xC0, 0xFF], &mut out), 1);
        assert_eq!(out, [0.5, -0.5]);
        out.clear();
        let u8f = PcmFormat::Int { bits: 8, bytes: 1, big_endian: false, signed: false };
        pcm(u8f, 1, &[0x80, 0xFF, 0x00], &mut out);
        assert_eq!(out, [0.0, 127.0 / 128.0, -1.0]);
        out.clear();
        let s24be = PcmFormat::Int { bits: 24, bytes: 3, big_endian: true, signed: true };
        pcm(s24be, 1, &[0x80, 0, 0, 0x40, 0, 0], &mut out);
        assert_eq!(out, [-1.0, 0.5]);
        out.clear();
        pcm(PcmFormat::Float { bits: 64, big_endian: true }, 1, &0.25f64.to_be_bytes(), &mut out);
        assert_eq!(out, [0.25]);
        // (G.711: the largest codes, and the smallest step about zero)
        assert_eq!(alaw(0xAA), 32256.0 / 32768.0);
        assert_eq!(alaw(0x2A), -32256.0 / 32768.0);
        assert_eq!(mulaw(0x80), 32124.0 / 32768.0);
        assert_eq!(mulaw(0xFF), 0.0);
    }

    #[test]
    fn codecs_are_named_as_android_names_them() {
        for c in [SoundCodec::Opus, SoundCodec::Vorbis, SoundCodec::Flac, SoundCodec::Mpeg { layer: 2 }] {
            assert_eq!(SoundCodec::of_mime(c.mime()), Some(c));
        }
        assert_eq!(SoundCodec::of_matroska("A_MPEG/L3", 0), Some(SoundCodec::Mpeg { layer: 3 }));
        assert!(!decodes_sound_mime("audio/mp4a-latm"));
        assert!(!decodes_sound_mime("audio/ac3"));
        assert!(decodes_sound_mime("audio/raw"));
    }
}
