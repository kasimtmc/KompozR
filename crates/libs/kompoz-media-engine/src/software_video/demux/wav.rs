//! WAV files (RIFF `WAVE`, and RF64 for those past 4 GiB): the `fmt ` chunk's format (PCM integers and floats,
//! A-law and µ-law, WAVE_FORMAT_EXTENSIBLE; MPEG audio inside a WAV too), then the `data` chunk read in pieces of
//! about 20 ms; a seek goes straight to the frame of its time.

use super::{Container, Demuxed, DemuxedTrack, Reader, SoundStream, Source};
use crate::software_video::CodedFrame;
use crate::software_video::presenter::SourceNext;
use crate::software_video::sound::SoundCodec;
use crate::types::TrackType;

pub(super) struct Wav {
    data: u64,
    end: u64,
    /// Bytes a frame (PCM), and frames a piece.
    frame: u64,
    piece: u64,
    rate: u32,
    at: u64,
    /// The data isn't PCM (MPEG audio): pieces have no times of their own after the first.
    compressed: bool,
}

impl Wav {
    /// (stage 21) A reader of PCM — or of any bytes in frames of `frame` bytes at `rate` frames a second: DSDIFF's
    /// bits, a byte of each channel a frame — from `data` to `end`, in pieces of about 20 ms (AIFF's, CAF's).
    pub(super) fn pieces(data: u64, end: u64, frame: u64, rate: u32) -> Wav {
        let piece = u64::from(rate / 50).max(1);
        Wav { data, end: end.max(data), frame: frame.max(1), piece, rate, at: data, compressed: false }
    }

    pub(super) fn open(source: &mut Source) -> Option<(Wav, Demuxed)> {
        let rf64 = source.read(0, 4) == b"RF64";
        let mut at = 12u64;
        let mut format = None;
        let mut data = None;
        let mut big_data: Option<u64> = None;
        for _ in 0..1024 {
            let h = source.read(at, 8);
            if h.len() < 8 {
                break;
            }
            let size = u64::from(u32::from_le_bytes(h[4..8].try_into().ok()?));
            match &h[..4] {
                b"ds64" if rf64 => {
                    let b = source.read(at + 8, 28);
                    big_data = b.get(8..16).map(|x| u64::from_le_bytes(x.try_into().unwrap_or([0; 8])));
                }
                b"fmt " => format = super::matroska::wave_format(&source.read(at + 8, size.min(1024))),
                b"data" => {
                    let size = if size == u64::from(u32::MAX) || (rf64 && big_data.is_some()) {
                        big_data.unwrap_or(source.len - at - 8)
                    } else {
                        size
                    };
                    data = Some((at + 8, (at + 8).saturating_add(size).min(source.len)));
                    break;
                }
                _ => {}
            }
            at = at + 8 + size + (size & 1);
        }
        let (codec, rate, channels) = format?;
        let (data, end) = data?;
        let (frame, compressed) = match codec {
            SoundCodec::Pcm(f) => ((f.bytes() * channels) as u64, false),
            _ => (1, true),
        };
        let frames = (end - data) / frame.max(1);
        let duration_us = if compressed { 0 } else { (u128::from(frames) * 1_000_000 / u128::from(rate)) as i64 };
        let track = DemuxedTrack {
            id: 1,
            kind: TrackType::AUDIO,
            mime: Some(codec.mime().into()),
            language: None,
            label: None,
            width: 0,
            height: 0,
            default: true,
        };
        // (MPEG audio in a WAV comes in pieces, not frames: listed, not played)
        let playable = matches!(codec, SoundCodec::Pcm(_)).then_some(codec);
        let stream = SoundStream { id: 1, codec: playable, config: Vec::new(), rate, channels, end_us: None };
        let demuxed = Demuxed {
            container: Container::Wav,
            webm: false,
            tracks: vec![track],
            video: None,
            sound: vec![stream],
            duration_us,
        };
        let piece = if compressed { 16 << 10 } else { u64::from(rate / 50).max(1) };
        Some((Wav { data, end, frame: frame.max(1), piece, rate, at: data, compressed }, demuxed))
    }
}

impl Reader for Wav {
    fn next(&mut self, source: &mut Source) -> SourceNext {
        if self.at >= self.end {
            return SourceNext::End;
        }
        let n = (self.piece * self.frame).min(self.end - self.at);
        let data = source.read(self.at, n);
        if data.is_empty() {
            return SourceNext::End;
        }
        let frame = (self.at - self.data) / self.frame;
        let pts_us = if self.compressed {
            if frame == 0 { 0 } else { super::UNKNOWN_US }
        } else {
            (u128::from(frame) * 1_000_000 / u128::from(self.rate.max(1))) as i64
        };
        self.at += data.len() as u64;
        SourceNext::Frame(CodedFrame { pts_us, key: true, data, t35: None })
    }

    fn seek(&mut self, _: &mut Source, us: i64) -> Option<i64> {
        if self.compressed {
            self.at = self.data;
            return Some(0);
        }
        let frame = (i128::from(us.max(0)) * i128::from(self.rate) / 1_000_000) as u64;
        let frames = (self.end - self.data) / self.frame;
        let frame = frame.min(frames);
        self.at = self.data + frame * self.frame;
        Some((u128::from(frame) * 1_000_000 / u128::from(self.rate.max(1))) as i64)
    }
}
