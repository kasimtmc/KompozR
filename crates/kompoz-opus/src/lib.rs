//! KompozR's own Opus decoder, written in Rust from the format's specifications (RFC 6716 with the updates of
//! RFC 8251 for the codec, RFC 7845 for the stream header and channel mappings), with no C code. It is the decoder KompozR's media engine has for Opus audio (from Ogg, Matroska/WebM and
//! MP4) on every platform.
//!
//! - Every mode and configuration of RFC 6716: SILK-only (narrow, medium and wide band; 10 to 60 ms), hybrid
//!   (super-wide and full band), CELT-only (narrow to full band; 2.5 to 20 ms), mono and stereo (SILK's mid/side
//!   prediction, CELT's intensity and dual stereo), all four frame packings (code 0 to 3, CBR and VBR, padding),
//!   packets of up to 120 ms.
//! - Mode switches between packets: the redundant CELT frames and the cross-fades of RFC 6716 4.5.
//! - Packet loss: SILK's and CELT's concealment as libopus does it ([`OpusDecoder::conceal`]), and SILK's in-band
//!   FEC (LBRR) from the next packet ([`OpusDecoder::decode_fec`]).
//! - The multistream layer (RFC 6716 appendix B's self-delimited framing) with channel mapping families 0, 1
//!   (Vorbis order, 1 to 8 channels, output reordered to the WAVE order) and 255 (any layout, no reordering; a
//!   mapping index of 255 is a silent channel).
//!
//! [`OpusHead`] reads the stream header (Ogg's and Matroska's `OpusHead`, MP4's `dOps`); [`OpusDecoder`] turns
//! each packet into interleaved `f32` samples, always at 48 kHz (nominal range -1..1, not clipped), with the
//! header's output gain applied and its pre-skip left for the caller to drop.
//!
//! SILK decodes at its internal rate in fixed point exactly as the reference decoder does, and is brought to
//! 48 kHz by the reference decoder's resampler; CELT decodes in floating point as libopus's float build does. The
//! range decoder's final state is exposed as [`OpusDecoder::final_range`], the value RFC 6716's test vectors check.
//!
//! The tests encode streams with the installed libopus tools (opusenc, ffmpeg's libopus) over every mode,
//! bandwidth, frame duration, bit rate, channel layout and mode switch, decode them with libopus (opusdec, and a
//! small C program linked to the installed libopus for what opusdec can't do: concealment, FEC, mapping family
//! 255) and with this decoder: every packet's final range matches libopus's, SILK's output is bit-exact, CELT's
//! differs by float rounding (about 1e-7), and RFC 6716's `opus_compare` passes on every stream, concealment and
//! FEC included. Damaged and random packets never panic.
//!
//! Where it comes from: the algorithms follow RFC 6716's reference decoder and libopus 1.6 (the same code: SILK's
//! fixed-point steps, CELT's float build, concealment and transitions), and its tables (`celt/tables_gen.rs`,
//! `silk/tables_gen.rs` and the small ones beside them) are libopus 1.6's values. Both are under the BSD 3-Clause
//! License of Xiph.Org, Skype Limited, Octasic, Jean-Marc Valin, Timothy B. Terriberry, CSIRO, Gregory Maxwell, Mark
//! Borgerding, Erik de Castro Lopo, Mozilla and Amazon; its text and the copyright notice are in KompozR's NOTICE
//! file, which must go with any copy of this crate, as source or built.

// Codec code follows the specifications' indexed notation (loops over sample, band and coefficient indices into
// several arrays at once) and passes a frame's many parameters to its stages.
#![allow(clippy::needless_range_loop, clippy::too_many_arguments)]

mod celt;
mod range;
mod silk;
mod simd;
mod stream;

use stream::StreamDecoder;

/// Why a packet could not be decoded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The data ends before the packet (or header) does.
    Truncated,
    /// The data breaks the format's rules.
    Invalid(&'static str),
    /// A feature this decoder does not know (a header version or channel mapping family it can't decode).
    Unsupported(&'static str),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Truncated => f.write_str("truncated Opus data"),
            Error::Invalid(what) => write!(f, "invalid Opus data: {what}"),
            Error::Unsupported(what) => write!(f, "unsupported Opus data: {what}"),
        }
    }
}

impl std::error::Error for Error {}

/// An Opus stream's identification header (RFC 7845 5.1): the channel layout of its streams, the samples to trim
/// at its start and its output gain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpusHead {
    /// The header's version (0 to 15 are compatible).
    pub version: u8,
    /// Output channels (1 to 255).
    pub channels: u8,
    /// Samples (at 48 kHz) to drop from the start of the decoded stream; the caller trims them.
    pub pre_skip: u16,
    /// The sample rate of the encoder's input (informative only; the output is 48 kHz).
    pub input_sample_rate: u32,
    /// Gain to apply to the output, in 1/256 dB.
    pub output_gain_q8: i16,
    /// The channel mapping family (0, 1 or 255; 2 decodes as 255 does).
    pub mapping_family: u8,
    /// Opus streams in each packet.
    pub streams: u8,
    /// How many of them are stereo (the first ones).
    pub coupled: u8,
    /// The decoded channel (2 per coupled stream, then 1 per mono stream) of each output channel; 255 is silence.
    pub mapping: Vec<u8>,
}

impl OpusHead {
    /// Parses an "OpusHead" packet (an Ogg stream's first packet; Matroska's CodecPrivate).
    pub fn parse(packet: &[u8]) -> Result<OpusHead, Error> {
        if packet.len() < 19 {
            return Err(Error::Truncated);
        }
        if &packet[..8] != b"OpusHead" {
            return Err(Error::Invalid("not an OpusHead packet"));
        }
        let le16 = |i: usize| u16::from_le_bytes([packet[i], packet[i + 1]]);
        let rate = u32::from_le_bytes([packet[12], packet[13], packet[14], packet[15]]);
        OpusHead::build(packet[8], packet[9], le16(10), rate, le16(16) as i16, packet[18], &packet[19..])
    }

    /// Parses the payload of MP4's `dOps` box (ISO/IEC 14496-12 Opus mapping: big-endian, no magic).
    pub fn from_dops(payload: &[u8]) -> Result<OpusHead, Error> {
        if payload.len() < 11 {
            return Err(Error::Truncated);
        }
        let be16 = |i: usize| u16::from_be_bytes([payload[i], payload[i + 1]]);
        let rate = u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]);
        OpusHead::build(payload[0], payload[1], be16(2), rate, be16(8) as i16, payload[10], &payload[11..])
    }

    /// A bare stereo stream (family 0, 2 channels, no pre-skip or gain).
    pub fn stereo() -> OpusHead {
        OpusHead {
            version: 1,
            channels: 2,
            pre_skip: 0,
            input_sample_rate: 48000,
            output_gain_q8: 0,
            mapping_family: 0,
            streams: 1,
            coupled: 1,
            mapping: vec![0, 1],
        }
    }

    fn build(
        version: u8,
        channels: u8,
        pre_skip: u16,
        input_sample_rate: u32,
        output_gain_q8: i16,
        mapping_family: u8,
        rest: &[u8],
    ) -> Result<OpusHead, Error> {
        if version >> 4 != 0 {
            return Err(Error::Unsupported("OpusHead version"));
        }
        if channels == 0 {
            return Err(Error::Invalid("no channels"));
        }
        let (streams, coupled, mapping) = if mapping_family == 0 {
            if channels > 2 {
                return Err(Error::Invalid("family 0 with more than 2 channels"));
            }
            (1, (channels == 2) as u8, (0..channels).collect())
        } else {
            if rest.len() < 2 + channels as usize {
                return Err(Error::Truncated);
            }
            (rest[0], rest[1], rest[2..2 + channels as usize].to_vec())
        };
        let head = OpusHead {
            version,
            channels,
            pre_skip,
            input_sample_rate,
            output_gain_q8,
            mapping_family,
            streams,
            coupled,
            mapping,
        };
        head.validate()?;
        Ok(head)
    }

    fn validate(&self) -> Result<(), Error> {
        if self.streams == 0 || self.coupled > self.streams || self.streams as u32 + self.coupled as u32 > 255 {
            return Err(Error::Invalid("stream counts"));
        }
        if self.mapping.len() != self.channels as usize {
            return Err(Error::Invalid("channel mapping length"));
        }
        let decoded = self.streams as u32 + self.coupled as u32;
        if self.mapping.iter().any(|&m| m != 255 && m as u32 >= decoded) {
            return Err(Error::Invalid("channel mapping index"));
        }
        match self.mapping_family {
            0 | 255 | 2 => Ok(()),
            1 if self.channels <= 8 => Ok(()),
            1 => Err(Error::Invalid("family 1 with more than 8 channels")),
            _ => Err(Error::Unsupported("channel mapping family")),
        }
    }
}

/// For family 1 (Vorbis order), the decoded channel of each WAVE-order output channel.
fn wave_from_vorbis(channels: usize) -> &'static [usize] {
    match channels {
        3 => &[0, 2, 1],
        5 => &[0, 2, 1, 3, 4],
        6 => &[0, 2, 1, 5, 3, 4],
        7 => &[0, 2, 1, 6, 5, 3, 4],
        8 => &[0, 2, 1, 7, 5, 6, 3, 4],
        1 => &[0],
        2 => &[0, 1],
        _ => &[0, 1, 2, 3],
    }
}

/// The largest packet duration (120 ms at 48 kHz).
const MAX_FRAME: usize = 5760;

/// An Opus decoder for a whole (possibly multistream) Opus track.
pub struct OpusDecoder {
    streams: Vec<StreamDecoder>,
    coupled: usize,
    channels: usize,
    /// For each output channel, its source: (stream, channel within the stream), or None for silence.
    sources: Vec<Option<(usize, usize)>>,
    gain: f32,
    buf: Vec<f32>,
    range_final: u32,
}

impl OpusDecoder {
    /// A decoder for the streams `head` describes. The output gain is applied; the pre-skip is not (the caller
    /// drops `head.pre_skip` samples at the start).
    pub fn new(head: &OpusHead) -> Result<OpusDecoder, Error> {
        head.validate()?;
        let nstreams = head.streams as usize;
        let coupled = head.coupled as usize;
        let channels = head.channels as usize;
        let streams = (0..nstreams).map(|s| StreamDecoder::new(if s < coupled { 2 } else { 1 })).collect();
        let source_of = |m: u8| -> Option<(usize, usize)> {
            let m = m as usize;
            if m == 255 {
                None
            } else if m < 2 * coupled {
                Some((m / 2, m % 2))
            } else {
                Some((m - coupled, 0))
            }
        };
        let sources = if head.mapping_family == 1 {
            wave_from_vorbis(channels).iter().map(|&v| source_of(head.mapping[v])).collect()
        } else {
            head.mapping.iter().map(|&m| source_of(m)).collect()
        };
        Ok(OpusDecoder {
            streams,
            coupled,
            channels,
            sources,
            gain: 10f32.powf(head.output_gain_q8 as f32 / (20.0 * 256.0)),
            buf: vec![0.0; 2 * nstreams * MAX_FRAME],
            range_final: 0,
        })
    }

    /// The output sample rate (always 48000).
    pub fn sample_rate(&self) -> u32 {
        48000
    }

    /// The output channel count.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Samples per channel (at 48 kHz) a packet decodes to, from its TOC (the first stream's, for multistream).
    pub fn packet_frames(packet: &[u8]) -> Result<usize, Error> {
        let toc = *packet.first().ok_or(Error::Truncated)?;
        let count = match toc & 3 {
            0 => 1,
            1 | 2 => 2,
            _ => (*packet.get(1).ok_or(Error::Truncated)? & 0x3F) as usize,
        };
        let n = count * stream::toc_frame_size(toc);
        if n == 0 || n > MAX_FRAME {
            return Err(Error::Invalid("packet duration"));
        }
        Ok(n)
    }

    /// The range decoder's final state of the last packet (the XOR over its streams), as RFC 6716's test vectors
    /// and `OPUS_GET_FINAL_RANGE` give it.
    pub fn final_range(&self) -> u32 {
        self.range_final
    }

    /// Decodes one packet (an Ogg, Matroska or MP4 packet) and appends its samples, interleaved in WAVE order, to
    /// `out`; returns the number of sample frames appended.
    pub fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<usize, Error> {
        if packet.is_empty() {
            return Err(Error::Truncated);
        }
        self.run(Some(packet), MAX_FRAME, false, out)
    }

    /// Conceals a lost packet of `frames` samples per channel (a multiple of 120, i.e. 2.5 ms, at most 120 ms):
    /// appends that many sample frames extrapolated from the previous packets.
    pub fn conceal(&mut self, frames: usize, out: &mut Vec<f32>) -> Result<usize, Error> {
        if frames == 0 || !frames.is_multiple_of(120) || frames > MAX_FRAME {
            return Err(Error::Invalid("concealment length"));
        }
        self.run(None, frames, false, out)
    }

    /// Recovers the lost packet (of `frames` samples per channel) before `next` from `next`'s in-band FEC data
    /// (SILK's LBRR); where there is none, conceals it. `next` is then decoded normally by [`decode`](Self::decode).
    pub fn decode_fec(&mut self, next: &[u8], frames: usize, out: &mut Vec<f32>) -> Result<usize, Error> {
        if frames == 0 || !frames.is_multiple_of(120) || frames > MAX_FRAME {
            return Err(Error::Invalid("concealment length"));
        }
        if next.is_empty() {
            return self.conceal(frames, out);
        }
        self.run(Some(next), frames, true, out)
    }

    /// Forgets everything between packets (after a seek).
    pub fn reset(&mut self) {
        for s in self.streams.iter_mut() {
            s.reset();
        }
        self.range_final = 0;
    }

    fn run(&mut self, packet: Option<&[u8]>, frame_size: usize, fec: bool, out: &mut Vec<f32>) -> Result<usize, Error> {
        let ns = self.streams.len();
        if packet.is_some_and(|p| p.len() < 2 * ns - 1) {
            return Err(Error::Truncated);
        }
        let mut data = packet;
        let mut frames = frame_size;
        let mut rng = 0u32;
        for s in 0..ns {
            let self_delimited = s != ns - 1;
            let buf = &mut self.buf[2 * s * MAX_FRAME..2 * (s + 1) * MAX_FRAME];
            let (n, used) = self.streams[s].decode(data, buf, frames, fec, self_delimited)?;
            if let Some(d) = data {
                data = Some(d.get(used..).ok_or(Error::Truncated)?);
                if s != ns - 1 && data.is_some_and(|d| d.is_empty()) {
                    return Err(Error::Truncated);
                }
            }
            if n == 0 {
                return Err(Error::Invalid("empty packet"));
            }
            if s > 0 && n != frames {
                return Err(Error::Invalid("streams of different durations"));
            }
            frames = n;
            rng ^= self.streams[s].range_final;
        }
        self.range_final = rng;
        let ch = self.channels;
        let base = out.len();
        out.resize(base + frames * ch, 0.0);
        let dst = &mut out[base..];
        for (c, src) in self.sources.iter().enumerate() {
            let Some((s, sc)) = *src else { continue };
            let sch = if s < self.coupled { 2 } else { 1 };
            let b = &self.buf[2 * s * MAX_FRAME..];
            for i in 0..frames {
                dst[i * ch + c] = b[i * sch + sc] * self.gain;
            }
        }
        Ok(frames)
    }
}
