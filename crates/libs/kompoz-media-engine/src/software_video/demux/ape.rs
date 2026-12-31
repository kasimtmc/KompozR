//! (stage 21) Monkey's Audio files (`.ape`; an ID3v2 tag before them passed over): the descriptor and header
//! (3.98 and later: `APE_DESCRIPTOR` then `APE_HEADER`; before: the one older header, its peak level and seek
//! element count where its flags say), the seek table — every frame's place —, then the frames, each a packet as
//! the decoder takes it: the blocks it holds and how many bytes before it to skip (its 32-bit words are aligned to
//! the first frame's start), then its bytes from there, rounded up to whole words. A seek goes straight to the
//! frame of its time. The decoder's configuration is the descriptor and header, from the `MAC `.

use super::{Container, Demuxed, Reader, SoundStream, Source};
use crate::software_video::CodedFrame;
use crate::software_video::presenter::SourceNext;
use crate::software_video::sound::SoundCodec;

/// The most frames a seek table is read for (a day of 44.1 kHz in frames of 73728 × 4 is ~13,000).
const MAX_FRAMES: u32 = 1 << 20;
/// The largest frame read (a frame of 294,912 blocks of 24-bit stereo, stored as is, is ~1.8 MB).
const MAX_FRAME: u64 = 16 << 20;

/// Where the file's `MAC ` is: at its start, or after an ID3v2 tag.
fn mac_at(source: &mut Source) -> Option<u64> {
    let head = source.read(0, 10);
    let junk = if head.starts_with(b"ID3") && head.len() == 10 {
        let size = head[6..10].iter().fold(0u64, |v, &b| (v << 7) | u64::from(b & 0x7F));
        10 + size + if head[5] & 0x10 != 0 { 10 } else { 0 }
    } else {
        0
    };
    (source.read(junk, 4) == b"MAC ").then_some(junk)
}

/// Whether the file is a Monkey's Audio file.
pub(super) fn starts(source: &mut Source) -> bool {
    mac_at(source).is_some()
}

pub(super) struct Ape {
    /// Each frame's place (its first byte), and where the frame data ends.
    frames: Vec<u64>,
    data_end: u64,
    blocks_per_frame: u32,
    final_blocks: u32,
    rate: u32,
    next: usize,
}

impl Ape {
    pub(super) fn open(source: &mut Source) -> Option<(Ape, Demuxed)> {
        let junk = mac_at(source)?;
        let b = source.read(junk, 64);
        let u16at = |o: usize| b.get(o..o + 2).map_or(0, |x| u16::from_le_bytes([x[0], x[1]]));
        let u32at = |o: usize| b.get(o..o + 4).map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
        let version = u16at(4);
        let (
            config,
            table_at,
            table_len,
            first,
            data_end,
            total_frames,
            blocks_per_frame,
            final_blocks,
            channels,
            rate,
        );
        if version >= 3980 {
            let (descriptor, header) = (u64::from(u32at(8)), u64::from(u32at(12)));
            let (table, wav) = (u64::from(u32at(16)), u64::from(u32at(20)));
            let data = u64::from(u32at(24)) | u64::from(u32at(28)) << 32;
            if !(52..=1024).contains(&descriptor) || !(24..=1024).contains(&header) {
                return None;
            }
            let h = source.read(junk + descriptor, 24);
            if h.len() < 24 {
                return None;
            }
            let h16 = |o: usize| u16::from_le_bytes([h[o], h[o + 1]]);
            let h32 = |o: usize| u32::from_le_bytes([h[o], h[o + 1], h[o + 2], h[o + 3]]);
            config = source.read(junk, descriptor + header);
            table_at = junk + descriptor + header;
            table_len = table;
            first = table_at + table + wav;
            data_end = first.saturating_add(data).min(source.len);
            (blocks_per_frame, final_blocks, total_frames) = (h32(4), h32(8), h32(12));
            (channels, rate) = (h16(18), h32(20));
        } else {
            let flags = u16at(8);
            let mut header = 32u64;
            if flags & 4 != 0 {
                header += 4;
            }
            total_frames = u32at(24);
            let seek_elements = if flags & 16 != 0 {
                let n = u32at(header as usize);
                header += 4;
                n
            } else {
                total_frames
            };
            let wav = if flags & 32 != 0 { 0 } else { u64::from(u32at(16)) };
            config = source.read(junk, 32);
            table_at = junk + header + wav;
            table_len = u64::from(seek_elements) * 4;
            first = table_at + table_len;
            data_end = source.len.saturating_sub(u64::from(u32at(20)));
            blocks_per_frame = match version {
                3950.. => 73_728 * 4,
                3900.. => 73_728,
                _ => 9_216,
            };
            final_blocks = u32at(28);
            (channels, rate) = (u16at(10), u32at(12));
        }
        if total_frames == 0 || total_frames > MAX_FRAMES || blocks_per_frame == 0 || final_blocks > blocks_per_frame {
            return None;
        }
        // (the seek table's places, from the `MAC `; the first frame's is where the header says)
        let table = source.read(table_at, table_len.min(u64::from(total_frames) * 4));
        let mut frames = vec![first];
        for e in table.as_chunks::<4>().0.iter().skip(1).take(total_frames as usize - 1) {
            let at = junk + u64::from(u32::from_le_bytes(*e));
            if at <= *frames.last()? || at >= data_end {
                break;
            }
            frames.push(at);
        }
        let blocks = u64::from(total_frames - 1) * u64::from(blocks_per_frame) + u64::from(final_blocks);
        // (the frames the seek table doesn't place aren't read: the stream ends sooner)
        let whole = frames.len() == total_frames as usize;
        let stream = SoundStream {
            id: 1,
            codec: (rate > 0 && channels > 0).then_some(SoundCodec::Ape),
            config,
            rate,
            channels: usize::from(channels),
            end_us: whole.then(|| super::samples_us(blocks, u64::from(rate))),
        };
        let demuxed = super::sound_file(Container::Ape, stream, super::samples_us(blocks, u64::from(rate)));
        let final_blocks = if whole { final_blocks } else { blocks_per_frame };
        Some((Ape { frames, data_end, blocks_per_frame, final_blocks, rate, next: 0 }, demuxed))
    }

    fn us(&self, frame: usize) -> i64 {
        super::samples_us(frame as u64 * u64::from(self.blocks_per_frame), u64::from(self.rate))
    }
}

impl Reader for Ape {
    fn next(&mut self, source: &mut Source) -> SourceNext {
        let Some(&at) = self.frames.get(self.next) else { return SourceNext::End };
        let end = self.frames.get(self.next + 1).copied().unwrap_or(self.data_end).max(at);
        let skip = (at - self.frames[0]) & 3;
        let len = (end - at + skip).next_multiple_of(4).min(MAX_FRAME);
        let bytes = source.read(at - skip, len);
        if bytes.len() as u64 <= skip {
            return SourceNext::End;
        }
        let last = self.next + 1 == self.frames.len();
        let blocks = if last { self.final_blocks } else { self.blocks_per_frame };
        let mut data = Vec::with_capacity(8 + bytes.len());
        data.extend(blocks.to_le_bytes());
        data.extend((skip as u32).to_le_bytes());
        data.extend(bytes);
        let pts_us = self.us(self.next);
        self.next += 1;
        SourceNext::Frame(CodedFrame { pts_us, key: true, data, t35: None })
    }

    fn seek(&mut self, _: &mut Source, us: i64) -> Option<i64> {
        let block = (i128::from(us.max(0)) * i128::from(self.rate) / 1_000_000) as u64;
        let frame = block / u64::from(self.blocks_per_frame);
        self.next = usize::try_from(frame).unwrap_or(usize::MAX).min(self.frames.len().saturating_sub(1));
        Some(self.us(self.next))
    }
}

#[cfg(test)]
mod tests {
    use super::super::VideoDemuxer;
    use crate::software_video::presenter::{CodedSource, SourceNext};
    use crate::software_video::sound::SoundDecoder;

    /// A file's samples as the engine decodes them.
    fn decoded(file: Vec<u8>) -> Vec<f32> {
        let mut d = VideoDemuxer::open_bytes(file).expect("an APE file");
        let s = d.info().sound[0].clone();
        let mut decoder = SoundDecoder::new(s.codec.expect("APE"), &s.config, s.rate, s.channels).unwrap();
        let mut out = Vec::new();
        while let SourceNext::Frame(f) = d.next() {
            decoder.decode(&f.data, &mut out).unwrap();
        }
        out
    }

    /// A file as most encoders write it — its WAVE header kept after the seek table, an ID3v2 tag before it — reads
    /// as the same frames.
    #[test]
    fn a_stored_wave_header_and_a_tag_before_are_passed_over() {
        let tone = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../kompoz-media/tests/media/tone.ape")).unwrap();
        let samples = decoded(tone.clone());
        assert_eq!(samples.len(), 2 * 48_000);
        let u32at = |o: usize| u32::from_le_bytes(tone[o..o + 4].try_into().unwrap()) as usize;
        let (descriptor, header, table) = (u32at(8), u32at(12), u32at(16));
        let mut file = tone[..descriptor + header + table].to_vec();
        file[20..24].copy_from_slice(&44u32.to_le_bytes());
        // (format flags: no longer "the WAVE header made, not stored")
        let flags = u16::from_le_bytes([file[descriptor + 2], file[descriptor + 3]]) & !32;
        file[descriptor + 2..descriptor + 4].copy_from_slice(&flags.to_le_bytes());
        for e in file[descriptor + header..].as_chunks_mut::<4>().0 {
            *e = (u32::from_le_bytes(*e) + 44).to_le_bytes();
        }
        file.extend(b"RIFF");
        file.extend([0; 40]);
        file.extend(&tone[descriptor + header + table..]);
        // (an ID3v2.4 tag of 10 bytes of padding)
        let mut tagged = vec![b'I', b'D', b'3', 4, 0, 0, 0, 0, 0, 10];
        tagged.extend([0; 10]);
        tagged.extend(&file);
        assert_eq!(decoded(file), samples);
        assert_eq!(decoded(tagged), samples);
    }
}
