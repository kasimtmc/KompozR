//! (stage 18) The MediaCodec engine's sound decoded by KompozR where its extension renderer mode says so (`PREFER`;
//! `ON` for a codec the device has no decoder of): Opus, Vorbis, FLAC and MPEG audio, through the same calls as a
//! MediaCodec decoder's ([`AudioCodec`]) so the engine's sound path stays one: a packet queued is decoded at once
//! into float samples, given out as an output buffer, the format said first as MediaCodec says it.

use super::ffi::{
    AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM, AMEDIACODEC_INFO_OUTPUT_FORMAT_CHANGED, AMEDIACODEC_INFO_TRY_AGAIN_LATER,
    AMediaCodecBufferInfo, Codec, Format,
};
use kompoz_media_engine::software_video::demux::UNKNOWN_US;
use kompoz_media_engine::software_video::sound::{SoundCodec, SoundDecoder};
use std::collections::VecDeque;

/// A sound track's decoder: the device's, or KompozR's.
pub(super) enum AudioCodec {
    Platform(Codec),
    Ours(Box<OwnSound>),
}

/// KompozR's decoder behind MediaCodec's calls.
pub(super) struct OwnSound {
    decoder: SoundDecoder,
    input: Vec<u8>,
    /// Decoded and not yet taken: time, samples (little-endian floats), flags.
    out: VecDeque<(i64, Vec<u8>, u32)>,
    current: Vec<u8>,
    /// The format is to be said (at the start, after a flush).
    shape_pending: bool,
    samples: Vec<f32>,
    /// The time the next packet's sound starts at, as the packets before it end: a packet whose container gives no
    /// time of its own (an Ogg page's after its first) is heard then.
    next_us: i64,
}

/// The largest packet taken (a FLAC frame of 8 channels of 32 bits at most is about this).
const LARGEST_PACKET: usize = 1 << 20;

impl OwnSound {
    /// KompozR's decoder of `mime`, from the extractor's format of the track (its `csd-*` buffers).
    pub(super) fn new(mime: &str, format: Option<&Format>, rate: u32, channels: usize) -> Option<OwnSound> {
        let codec = SoundCodec::of_mime(mime).filter(|c| c.decodes() && !matches!(c, SoundCodec::Pcm(_)))?;
        let csd = |n: &std::ffi::CStr| format.and_then(|f| f.buffer(n)).unwrap_or_default();
        let config = match codec {
            // (Android's: the identification header, then the setup header; the comment header left out)
            SoundCodec::Vorbis => {
                let (ident, setup) = (csd(c"csd-0"), csd(c"csd-1"));
                let comment = b"\x03vorbis\0\0\0\0\0\0\0\0\x01".to_vec();
                xiph_lace(&[ident, comment, setup])
            }
            // (OpusHead; "fLaC" and the metadata blocks; (stage 21) ALAC's magic cookie)
            SoundCodec::Opus | SoundCodec::Flac | SoundCodec::Alac => csd(c"csd-0"),
            _ => Vec::new(),
        };
        OwnSound::with_config(mime, &config, rate, channels)
    }

    /// KompozR's decoder of `mime` made with `config` as KompozR's demuxers give it
    /// ([`SoundDecoder::new`]'s).
    pub(super) fn with_config(mime: &str, config: &[u8], rate: u32, channels: usize) -> Option<OwnSound> {
        let codec = SoundCodec::of_mime(mime).filter(|c| c.decodes() && !matches!(c, SoundCodec::Pcm(_)))?;
        let decoder = match SoundDecoder::new(codec, config, rate, channels) {
            Ok(d) => d,
            Err(e) => {
                crate::android::log_error(&format!("kompoz: KompozR's {mime} decoder: {e}"));
                return None;
            }
        };
        crate::android::log_line(&format!("kompoz: media player: KompozR's {mime} decoder (MediaCodec engine)"));
        Some(OwnSound {
            decoder,
            input: vec![0; LARGEST_PACKET],
            out: VecDeque::new(),
            current: Vec::new(),
            shape_pending: true,
            samples: Vec::new(),
            next_us: 0,
        })
    }
}

/// Packets laced as Xiph's (Matroska's `CodecPrivate` of Vorbis): their count less one, each length but the last's.
fn xiph_lace(packets: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![(packets.len() - 1) as u8];
    for p in &packets[..packets.len() - 1] {
        out.extend(std::iter::repeat_n(255u8, p.len() / 255));
        out.push((p.len() % 255) as u8);
    }
    for p in packets {
        out.extend_from_slice(p);
    }
    out
}

impl AudioCodec {
    pub(super) fn flush(&mut self) {
        match self {
            AudioCodec::Platform(c) => c.flush(),
            AudioCodec::Ours(o) => {
                o.out.clear();
                o.current.clear();
                o.decoder.reset();
            }
        }
    }

    pub(super) fn name(&self) -> String {
        match self {
            AudioCodec::Platform(c) => c.name(),
            AudioCodec::Ours(o) => format!("KompozR's {}", o.decoder.codec().mime()),
        }
    }

    /// An input buffer to fill: its index and bytes (none while enough is decoded and not taken).
    pub(super) fn input(&mut self, timeout_us: i64) -> Option<(usize, &mut [u8])> {
        match self {
            AudioCodec::Platform(c) => c.input(timeout_us),
            AudioCodec::Ours(o) if o.out.len() >= 4 => None,
            AudioCodec::Ours(o) => Some((0, &mut o.input[..])),
        }
    }

    /// The input buffer filled with `size` bytes of the packet of `time_us`: decoded at once by ours.
    pub(super) fn queue(&mut self, index: usize, size: usize, time_us: i64, flags: u32) -> bool {
        match self {
            AudioCodec::Platform(c) => c.queue(index, size, time_us, flags),
            AudioCodec::Ours(o) => {
                if flags & AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM != 0 {
                    o.out.push_back((time_us, Vec::new(), AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM));
                    return true;
                }
                o.samples.clear();
                let time_us = if time_us == UNKNOWN_US { o.next_us } else { time_us };
                let packet = &o.input[..size.min(o.input.len())];
                // (a packet that fails: nothing of it heard, the next one's time going on)
                if let Err(e) = o.decoder.decode(packet, &mut o.samples) {
                    crate::android::log_error(&format!("kompoz: {}: {e}", o.decoder.codec().mime()));
                }
                let (rate, channels) = (o.decoder.sample_rate().max(1) as i64, o.decoder.channels().max(1) as i64);
                o.next_us = time_us + o.samples.len() as i64 / channels * 1_000_000 / rate;
                if !o.samples.is_empty() {
                    let bytes = o.samples.iter().flat_map(|s| s.to_le_bytes()).collect();
                    o.out.push_back((time_us, bytes, 0));
                }
                true
            }
        }
    }

    /// The next output buffer's index (or MediaCodec's information) and what it is.
    pub(super) fn output(&mut self, timeout_us: i64) -> (isize, AMediaCodecBufferInfo) {
        match self {
            AudioCodec::Platform(c) => c.output(timeout_us),
            AudioCodec::Ours(o) => {
                let none = AMediaCodecBufferInfo { offset: 0, size: 0, presentation_time_us: 0, flags: 0 };
                let Some((time, bytes, flags)) = o.out.pop_front() else {
                    return (AMEDIACODEC_INFO_TRY_AGAIN_LATER, none);
                };
                if o.shape_pending && flags == 0 {
                    // (the decoder's format known once it has decoded: said before its first samples)
                    o.shape_pending = false;
                    o.out.push_front((time, bytes, flags));
                    return (AMEDIACODEC_INFO_OUTPUT_FORMAT_CHANGED, none);
                }
                o.current = bytes;
                let info = AMediaCodecBufferInfo {
                    offset: 0,
                    size: o.current.len() as i32,
                    presentation_time_us: time,
                    flags,
                };
                (0, info)
            }
        }
    }

    pub(super) fn output_bytes(&self, index: usize, info: &AMediaCodecBufferInfo) -> &[u8] {
        match self {
            AudioCodec::Platform(c) => c.output_bytes(index, info),
            AudioCodec::Ours(o) => &o.current,
        }
    }

    pub(super) fn release(&mut self, index: usize) {
        match self {
            AudioCodec::Platform(c) => c.release(index, false),
            AudioCodec::Ours(o) => o.current.clear(),
        }
    }

    /// The output's channels, rate and whether its samples are floats (else 16 bits).
    pub(super) fn output_shape(&self) -> Option<(i32, i32, bool)> {
        match self {
            AudioCodec::Platform(c) => {
                let f = c.output_format()?;
                Some((f.int(c"channel-count")?, f.int(c"sample-rate")?, f.int(c"pcm-encoding") == Some(4)))
            }
            AudioCodec::Ours(o) => Some((o.decoder.channels() as i32, o.decoder.sample_rate() as i32, true)),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn vorbis_headers_are_laced_as_xiph_does() {
        let laced = super::xiph_lace(&[vec![1; 30], vec![3; 300], vec![5; 10]]);
        assert_eq!(&laced[..4], &[2, 30, 255, 45]);
        assert_eq!(laced.len(), 4 + 340);
    }
}
